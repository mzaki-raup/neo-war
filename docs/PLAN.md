# Neo War — Implementation Plan

Concrete tasks for milestones M0–M3 from [ROADMAP.md](ROADMAP.md), each with a check that proves it works. Later milestones are outlined only; they get detailed when they are next.

Format: **task → verify**.

## Working rules

- Rules go in `neowar-shared` first, with tests, before any server or client code uses them.
- Every server feature has an integration test against a real PostgreSQL using the test clock.
- No number is written into code. It goes into `GameConfig`.
- Dependencies are declared once, in `[workspace.dependencies]`, with exact versions for Bevy and bevy_egui.
- A task is done when its check passes and `cargo fmt`, `cargo clippy -- -D warnings` and `cargo test` are clean.

## Before starting

The design questions are settled; see [PROPOSAL.md §7](PROPOSAL.md#7-decisions-on-open-questions).

1. Run `git init`. The folder is not yet a repository.
2. Check which Bevy release is current and which bevy_egui release matches it; pin both.

## M0 — Foundation

Status (2026-12-22): 0.1 and 0.3–0.6 are done and verified locally. 0.7 is written but has never run, because the repository has no remote yet. 0.2 is moved to M8: development uses the locally installed PostgreSQL through `db/.env`, and Docker is not installed on the development machine.

Local database note: connect with `PG_HOST=localhost`, not `127.0.0.1`. On the development machine `127.0.0.1:5432` belongs to a WSL-forwarded PostgreSQL with different accounts.

| # | Task | Verify |
|---|---|---|
| 0.1 | Create the workspace and five empty crates under `crates/`. | `cargo build --workspace` succeeds. |
| 0.2 | *(Moved to M8.)* Add a Docker Compose file for PostgreSQL and the server. | `docker compose up` gives a running server. |
| 0.3 | Server: read settings from the environment, connect with SQLx, run migrations at startup. | Server starts against an empty database and creates the migrations table. |
| 0.4 | Server: `GET /api/health` returns server time and database status. | An integration test calls it and gets 200. |
| 0.5 | `Clock` trait with system and test implementations, passed through server state. | A test advances the test clock and sees the new time in `/api/health`. |
| 0.6 | Integration test harness: a fresh database per test, server on a random port. | Two tests run in parallel without sharing data. |
| 0.7 | CI workflow: fmt, clippy, test, with a PostgreSQL service. | CI is green on a pushed commit. |

## M1 — Accounts and admin

Status (2026-12-22): 1.1–1.8 are done and covered by 29 passing tests. 1.9 and 1.10 are built and start without crashing, but their screens have not been checked by hand yet.

Decisions made while building:

- Accounts created by the admin, and passwords reset by the admin, must be changed at first sign-in, the same as the bootstrap admin. The game client therefore has a change-password screen too.
- `GET /api/me` was added so a client can ask who it is signed in as. It is the route used to test the forced password change, since `/api/me/state` arrives in M2.
- An admin cannot disable their own account or change their own role, so there is always a working admin.
- The login limit is 5 failures per username and 20 per client address in 15 minutes. It is held in memory. Behind a reverse proxy the address is the proxy's; revisit in M8.
- Usernames are stored lower-case: 3–32 letters, digits or underscores. Passwords need at least 8 characters.

Added after M1 (2026-12-22), tasks 1.11–1.13: the game client also runs in the browser, and an account has one session at a time. Changing your own password no longer needs to end other sessions, because there are none.

| # | Task | Verify |
|---|---|---|
| 1.1 | Migration: `users`, `sessions`. | Migration applies and rolls forward on an existing database. |
| 1.2 | Protocol types for login, password change, user management. | Round-trip serde tests. |
| 1.3 | Bootstrap: create the admin from environment variables when `users` is empty. | Test: empty database → one admin with `must_change_password`. A second start adds nothing. |
| 1.4 | Login, logout, session lookup middleware, Argon2id. | Tests: correct login → token; wrong password → 401; expired or logged-out token → 401. |
| 1.5 | Forced password change: block all other calls while the flag is set. | Test: a flagged user gets 403 on `/api/me`, then 200 after changing the password. |
| 1.6 | Admin routes: list, create, disable, enable, reset password, set role; admin-only guard. | Tests: a player gets 403 on every admin route; a disabled user's next request fails. |
| 1.7 | Login rate limit. | Test: repeated failures are refused; the limit clears as the test clock advances. |
| 1.8 | `neowar-net`: `login`, `logout`, `change_password`, admin user calls. | The integration tests above are rewritten to use it. |
| 1.9 | Admin client: login, forced password change, user table with create / disable / reset. | By hand: the M1 exit scenario in the roadmap. |
| 1.10 | Game client: Bevy app with a login screen in egui; network calls off the main thread. | By hand: log in as the new player; a wrong password shows an error; the window never freezes. |
| 1.11 | One session per account: login replaces the previous session (`sessions.user_id` unique). | Tests: a second login makes the first token fail with 401, in both directions; different users do not affect each other. |
| 1.12 | Game client returns to the sign-in screen when its session is replaced (asks `/api/me` every 5 s). | By hand: sign in on the desktop, then in the browser; the desktop shows the signed-out message. And the reverse. |
| 1.13 | Browser build: `neowar-net` and the client compile to WASM; the server serves `web/` at `/`. | `scripts/build-web.ps1` succeeds; the sign-in screen works at `http://127.0.0.1:8080/`. |

## M2 — Island and merge

Status (2026-12-23): 2.1–2.9 are done and covered by tests (58 in the workspace). 2.10 and 2.11 are built. Checked in a browser: the grid, the 16 soldiers with level numbers, the unit name under the cursor, and one merge end to end. Not yet checked by hand: moving a unit, the refusal message, drop highlights, pan and zoom, and the desktop window.

Decisions made while building:

- A player's island is created the first time that user asks for their state or sends a command, not when the account is created. One code path then covers new accounts, the bootstrap admin and accounts that existed before M2. Admins get an island too if they play.
- `apply(state, config, command)` takes no time and no random generator yet, and there is no `settle`: nothing in M2 has a timer or a dice roll. They are added in M3 with bandits and loot.
- Units have no "away", "reserve" or "wounded" status yet, so the merge rule's "both idle" check has nothing to test. It arrives with those states.
- A refused command answers `422` with the rule's code (`units_differ`, `level_cap_reached`, `tile_occupied`, `out_of_bounds`, `unit_not_found`, `same_unit`).
- `players` has only `user_id`, `state`, `updated_at`. The world position and shield columns are added with the world map in M6.
- The live config is loaded once at startup. Editing it while the server runs is M3.
- The invariant test for merges uses a fixed-seed random command sequence rather than a property-testing library, to avoid a dependency.
- Unit level names are part of `GameConfig` (20 per branch). The client shows "Grunt (Lv 1)" for the unit under the cursor.
- Placeholder art: units are coloured rectangles with their level number; the grid is drawn as lines.

| # | Task | Verify |
|---|---|---|
| 2.1 | `GameConfig` (grid, unit stats, level caps, start units) with `default()` and `validate()`. | Test: the default validates; a config with a zero growth factor is rejected. |
| 2.2 | `PlayerState` with grid and units; `PlayerState::new(config)` places 16 level-1 soldiers. | Test: new state has 16 units on distinct in-bounds tiles. |
| 2.3 | Rule `Merge`: same branch, level and flag; both idle; result within level cap. | Tests for each refusal reason. Property test: total unit value (2^(level−1) summed) is unchanged by any merge. |
| 2.4 | Rule `Move`: unit to a free in-bounds tile. | Tests: occupied and out-of-bounds are refused. |
| 2.5 | Migration: `players` and `game_configs`; store the default config as version 1 at first start. | Test: after first start, one config row exists. |
| 2.6 | Create the player row with a new `PlayerState` when a user is created. | Test: a newly created user can fetch state. |
| 2.7 | `GET /api/config`, `GET /api/me/state`, `POST /api/me/commands` with row lock, settle, apply, save. | Tests: a merge persists across fetches; 50 concurrent merges of the same pair produce exactly one success. |
| 2.8 | `neowar-net`: `get_config`, `get_state`, `send_command`. Start of the bot client. | Test: the bot merges 16 soldiers down to the level cap. |
| 2.9 | Client: isometric projection and picking functions. | Unit tests: `screen(grid(p)) == p` for every tile; picking tile centres returns that tile. |
| 2.10 | Client: draw the grid and units from `PlayerState`; camera pan and zoom. | By hand: 16 soldiers appear on a diamond grid. |
| 2.11 | Client: drag and drop to merge or move; valid targets highlighted using the shared rules; refusals shown. | By hand: the M2 exit scenario. Dropping on an invalid target sends nothing. |

## M3 — Bandits, loot and config

Status (2026-12-23): 3.1–3.9 and 3.12 are done and covered by tests. 3.10 and 3.11 are built. Checked by hand in the browser client: camps on the grid, the attack panel, a won and a lost fight with their reports, healing with its countdown, the healed unit arriving in the reserve by itself, and placing it on a free tile. Not checked by hand: the admin client's new screens (they compile; the routes behind them are tested), and the desktop build of the game client.

Decisions made while building:

- `apply` now takes the time and a random seed, and `settle` exists. The server draws a fresh seed for every command and stores it in the battle report.
- A bandit camp's respawn level is `player level + the slot's first level − 3`, kept within the defined bandit levels. On a new island the slots have levels 1–6, so the six camps always spread from two levels below the player to three above.
- Bandit strength was set so that the start army (two level-4 units after merging) can clear a new island whatever the dice say; a test checks 200 different seeds.
- **Balance finding from the bot (3.12):** after about six simulated hours the player reaches level 9, every camp is then level 7 or higher, and two level-4 units cannot beat any of them. Progress stops until units can be trained (M4). This is expected for M3 and should be looked at again once training exists.
- Healing cost and time are a share (25%) of a unit's training cost and time. The training numbers are therefore in the config already, although training itself is M4.
- The wounded pools hold 10 units each without buildings: one for army, one shared by navy and air.
- "A marching unit cannot be picked" (3.4) has nothing to test until marches exist in M6. A unit in the reserve or wounded cannot be picked, and that is tested.
- Player level is not stored; it is derived from XP and the config's XP table.
- An island saved by an older build (lower `schema_version`) is replaced by a new island when it is next loaded. Acceptable before the first release only; revisit in M8.
- The live config is swapped in memory on save. Clients notice through `config_version` in every state response and fetch the config again; the `ConfigChanged` push waits for the WebSocket.
- Config JSON must be read with exact float parsing (`serde_json`'s `float_roundtrip`), or a stored battle report would not compare equal to its replay.
- **Admin config editor (3.10):** the editor is the whole config as JSON text, checked on save, with history and "load an old version into the editor" for rollback. Typed forms per section were planned; the text editor covers every number with far less code. Revisit if editing JSON proves error-prone.
- The client's countdowns use the real clock, not the game-frame clock, which falls behind when a browser throttles a tab.
- **Client (3.11):** camps are red tiles with their level. Clicking one opens the attack panel with the bandit force and a force picker (the strongest units are pre-picked). The battle result is a round-by-round text report, not an animation. The reserve and the wounded are lists in the corner window; "Place" then a click on a free tile puts a reserve unit on the grid.

| # | Task | Verify |
|---|---|---|
| 3.1 | Config: combat constants, loot tables, XP table, bandit settings, wounded ratios, healing cost. | `validate()` tests for each new section. |
| 3.2 | `combat::resolve` as specified in [DESIGN.md §6](DESIGN.md#6-combat). | Tests: same seed → same report; a much stronger side wins without losses; a tie in rounds goes to the defender. |
| 3.3 | State: resources, items, XP and level, reserve, wounded pool, bandit camps with respawn time. | New-state test: 6 camps, levels 1–6. |
| 3.4 | Rule `AttackBandits`: build the force, resolve, apply casualties, loot and XP, remove the camp, set respawn. | Tests: a win grants loot within table ranges; losses beyond wounded capacity are gone; a marching unit cannot be picked. |
| 3.5 | `settle`: respawn due camps; complete due healing. | Test: with the test clock, a camp is back after 30 minutes and not before. |
| 3.6 | Rules `Heal` and `PlaceFromReserve`. | Tests: healing charges the cost and returns the unit to the reserve when due. |
| 3.7 | Migration: `battle_reports`; store a report per fight; `GET /api/reports`. | Test: the report replays to the same result with its stored seed. |
| 3.8 | Admin config API: get, save with version check, history; live swap. | Tests: a stale save is rejected; an invalid config is rejected; a saved loot change affects the next fight. |
| 3.9 | Admin grant and player inspection routes. | Test: a grant appears in the player's state. |
| 3.10 | Admin client: config editor (typed forms per section), history, rollback; player inspector. | By hand: change a loot value, see it in the next drop. |
| 3.11 | Client: resource bar, bandit camps, force picker, battle playback, reserve tray, wounded panel. | By hand: the M3 exit scenario. |
| 3.12 | Bot: clear the island repeatedly; print resources and level over simulated hours. | The run completes; output is used for a first balance look. |

## M4 — HQ, buildings and training

Status (2026-12-23): rules, server tests and the client are built. The exit check passes: `training_started_before_logging_out_is_done_at_the_next_login` starts a training job, logs out, moves the test clock a week, shows that the stored island was not touched, and finds the unit in the reserve at the next login.

What was built:

- Buildings in state and config: HQ, Camp and Barracks. Commands `build`, `upgrade`, `move_building` and `train`; `settle` finishes construction and training.
- The HQ level sets the grid size, the force size, the highest level of other buildings and how many Barracks are allowed. Its own upgrade needs a player level.
- The Camp's level adds to the army level cap; units can be trained at any level up to the cap less 2. Each Barracks level is one training place.
- Client: a build menu in the corner window, a panel per building (upgrade, move, train), countdowns for construction and training.

Decisions made while building:

- **No tech tree yet, so the HQ alone unlocks the Camp and the Barracks.** (Changed in M5: research gates them.)
- **Only the army can be trained.** (Changed in M5: navy and air force follow the same pattern.)
- A building covers a square of tiles (HQ and Camp 2×2, Barracks 1×1) and stores its own size, so a later config change does not reshape buildings that already stand.
- When the HQ finishes a level the grid grows on all sides and everything shifts inwards, so the island stays centred. Bandit camps therefore end up away from the edge.
- A building keeps working at its old level while it is upgraded. A building under first construction does nothing.
- **The first construction of a building needs no build tools; upgrades do** (the design says both do). Build tools are a random drop, and needing one for the first HQ could block a new player on bad luck alone.
- Building cost and time double with each level, like training.
- Training has no waiting queue: a unit starts at once or is refused when every place is taken.
- New fields in the stored island and the stored config have defaults, so M3 islands and configs keep working. No island reset this time.
- The HQ's march slots (design table) are left for M6, where marches exist.
- Checked by hand in the browser client: the build menu, placing the HQ with its outline, the construction countdown, the island growing to 14×14 when the HQ finished, a refusal for an occupied tile, building a Barracks, its panel (upgrade blocked until the HQ is upgraded) and starting a training job. Not checked by hand: the Camp, upgrades, moving a building, and the desktop build.
- Known rough edges in the client: grid lines are drawn over building sprites; and a click that lands on a menu entry in the same frame as the pointer arrives there (a touch tap, or automation) is also taken as a click on the island, which cancels the placement just started. A mouse does not trigger it. Fix both when the client gets real art and touch input.
- **Balance finding from the building bot:** in 8 simulated hours it reaches player level 15, HQ 4, Camp 4 and a level-8 unit, winning 102 of 102 fights and training 79 units. Food is the bottleneck (it ends each half hour near 0), while oil piles up past 11,000 because only buildings use it until the navy and air force exist. Look at food income and oil sinks again in M5.

## M5 — Tech tree and all branches

Status (2026-12-23): rules, server tests and the client are built. The exit check passes: `a_bot_reaches_every_building_and_researches_every_node` starts from a new account and, using only game actions, owns all 13 buildings and has researched all 18 tech nodes after 6.1 simulated hours (77 of 77 fights won, 67 units trained, units of all three branches on the island).

What was built:

- **Tech tree** in config: 9 unlock nodes (researched once, for gold and oil) and 9 upgrade nodes (attack, hit points and training speed for each branch; up to level 10; gold and tech crates; never above the Tech Center's level). Command `research`; one node at a time; finished in `settle`.
- **Every building but the HQ now needs its unlock node.** This replaces the M4 stopgap where the HQ alone unlocked Camp and Barracks.
- **Navy and air force** through the same pattern as the army: Shipyard and Dock, Airfield and Hangar.
- **Hospital and Repair Center:** each level adds 10 to its wounded pool and makes healing 10% faster.
- **Special Force Center:** command `convert_special` turns an ordinary army unit on the grid into a special-force unit for gold, food, oil, gems and pearls. Each center level allows units three levels higher.
- **Command Center and heroes:** commands `hire_hero` and `assign_hero`. Four hero templates in config. The Command Center level is the number of heroes a player may own.
- **Combat bonuses:** research and the leading hero raise attack and hit points per branch. The bonuses are stored in the battle report, so a report still replays exactly (`BattleReport::replay`).
- Client: a Research window (every node with its state, effect, price, time and what is missing), panels for the new buildings (convert, hire, lead), training in Dock and Hangar, and "Elite" units marked with a star.

Decisions made while building:

- **One hero leads all attacks.** The design says a hero is assigned to a march or stationed at base; there are no marches until M6, so for now the player picks one leader whose bonuses apply to island attacks, and every hero's training bonus applies at base. The first hero hired leads by default. Revisit with marches in M6.
- Heroes gain the same XP as the player from a won fight they lead; each hero level makes its bonuses 10% better.
- **March speed research is left out** (the design lists it) until marches exist in M6. The Communication Center can be built and upgraded but does nothing until the world map exists.
- A tech node may only require nodes listed before it in the config. That makes cycles impossible and is checked on save.
- Research needs an HQ; a node can also ask for an HQ level. A building that no node names needs no research.
- Building specs moved from three named fields to a table keyed by building kind. An M4 config stored in a database falls back to the default table.
- Checked by hand in the browser client: the Research window (all nodes, only the available one enabled), starting research and its countdown, the Command Center panel, and hiring a hero who then leads attacks. Not checked by hand: navy and air buildings, the Hospital and Repair Center, special-force conversion, upgrade research, and the desktop build. The rules behind them are tested.
- **Balance finding from the bot:** gold is now the bottleneck (it ends most half hours near 0) and food piles up past 8,000, the reverse of M4, because research and thirteen buildings cost gold and oil but no food. Oil no longer piles up. Tune in M8.

## M6–M8 — Outline

Detailed when reached. The main pieces and the one check that matters most for each:

| Milestone | Main pieces | Key check |
|---|---|---|
| M6 | `world_objects`, `marches`; placement; populator; visibility; march loop; WebSocket hub; world view screen. | Restart-safe marches; a fog test that asserts nothing outside the radius is ever returned. |
| M7 | Raid resolution with two-player locking; loot limits; shields; offline defence reports. | Two bots raid each other; concurrent raids on one target stay consistent. |
| M8 | Balance simulation; deployment guide; backup and restore; reconnect handling; metrics. | Restore from a backup into a clean server and continue playing. |

## Risks to watch while executing

| Risk | Sign | Response |
|---|---|---|
| Bevy upgrade breaks the client mid-milestone | A new Bevy release lands | Do not upgrade until the milestone's exit check passes. |
| `PlayerState` grows awkward | Rules need many unrelated fields at once, or documents exceed ~100 KB | Split a part into its own table; the shared rules interface stays the same. |
| The client drifts ahead of the server | A screen exists with no server rule behind it | Stop; write the rule and its tests first. |
| Config forms become a large hand-written UI | The admin editor takes longer than the feature it tunes | Fall back to a validated raw JSON editor for that section. |
