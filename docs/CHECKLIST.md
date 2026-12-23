# Neo War — milestone checklist

How far the milestones of [ROADMAP.md](ROADMAP.md) have got.

States: `Completed` · `In-Progress` · `Pending`. A row moves only after the
work is verified: its tests pass, the gate is green, and where there is a
screen it was tried in the running game. A check that was **not made** is
written in the Notes column and never implied.

The exit criterion under each heading is quoted from the roadmap. What is to
be done, by id, is in [TASKS.md](TASKS.md); how each milestone was built and
what was decided is in [PLAN.md](PLAN.md).

Last updated: 2026-12-23

## Planning
> **Done when:** the proposal, design, architecture and roadmap are written and the open questions are answered.

| Item | State | Notes |
|---|---|---|
| Proposal, design, architecture, roadmap, plan | Completed | `docs/`, from `Ideas.md` and `Proposal.md` |
| Open questions answered | Completed | Seven, confirmed 2026-12-22 — `docs/PROPOSAL.md` §7 |
| Project rules for Claude | Completed | `CLAUDE.md`, `.claude/` |
| Ledger files | Completed | `docs/TASKS.md`, this file, `docs/CHANGELOG.md`, `docs/DECISIONS.md`, `docs/GOTCHAS.md` |
| Git remote and a first CI run | In-Progress | Pushed to Forgejo and GitHub on 2026-12-23. GitHub CI is green on `b56ff38`; Forgejo CI is not green yet (FEAT-0010) |

## M0 — Foundation
> **Exit:** Workspace builds; CI is green; server answers a health check against PostgreSQL.
>
> **Two of three met 2026-12-22.** The workspace builds and the health check is tested. **Met on GitHub 2026-12-23:** CI is green on `b56ff38` (fmt, clippy, tests), after the runner was given the Linux packages Bevy needs and the M5 bot test was fixed. **Not met on Forgejo:** its own workflow runs but has not passed; the database secrets are not set.

| Item | State | Notes |
|---|---|---|
| Workspace and five crates | Completed | |
| Server settings, SQLx, migrations at startup | Completed | |
| Health check and the `Clock` trait | Completed | Tested with the test clock |
| Test harness: a database per test | Completed | Tests run in parallel |
| CI workflow | In-Progress | Green on GitHub (`b56ff38`); not yet on Forgejo (FEAT-0010) |
| Docker Compose file | Pending | Moved to M8 (BACKLOG: FEAT-0010); development uses the local PostgreSQL |

## M1 — Accounts and admin
> **Exit:** Admin bootstraps, creates a player; the player logs in from the game client.
>
> **Met 2026-12-22** by tests; signing in was seen in the browser client. The admin client's screens were not tried by hand.

| Item | State | Notes |
|---|---|---|
| Users, sessions, Argon2id, bootstrap admin | Completed | |
| Forced password change | Completed | |
| Admin routes and guard | Completed | |
| Login rate limit | Completed | In memory; behind a proxy it sees the proxy's address (CR-0001) |
| One session per account | Completed | |
| Admin client: sign-in and user table | Completed | Compiles and starts; **screens not tried by hand** |
| Game client: sign-in, on desktop and in the browser | Completed | Tried in the browser; **desktop window not tried by hand** |

## M2 — Island and merge
> **Exit:** A player sees their island and merges 16 soldiers, with the server deciding every merge.
>
> **Met 2026-12-23.** A bot merges 16 soldiers down to the level cap; 50 concurrent merges of one pair give exactly one success.

| Item | State | Notes |
|---|---|---|
| `GameConfig` and `PlayerState` | Completed | |
| Merge and move rules | Completed | Every refusal tested |
| Command pipeline with row lock | Completed | |
| Unit level names | Completed | 20 per branch |
| Client: island, drag and drop | Completed | Grid, units, names and one merge seen in the browser; **moving a unit, refusals, highlights, pan and zoom not tried by hand** |

## M3 — Bandits, loot and config
> **Exit:** A player beats bandit camps and gains loot and XP; the admin retunes numbers live.
>
> **Met 2026-12-23.** Tests cover fights, loot, XP and a config change taking effect in the next fight; a won and a lost fight were seen in the browser.

| Item | State | Notes |
|---|---|---|
| Combat with replayable reports | Completed | |
| Bandit camps, loot, XP, respawn | Completed | |
| Wounded, healing, reserve | Completed | Tried in the browser |
| Live config: save, history, rollback | Completed | Routes tested |
| Admin grant and player inspection | Completed | Routes tested; used through the API |
| Admin client: config editor and player inspector | Completed | **Screens not tried by hand** |
| Client: camps, attack window, battle report | Completed | Tried in the browser |

## M4 — HQ, buildings and training
> **Exit:** A player builds an HQ, a Camp and Barracks, and trains soldiers that finish while offline.
>
> **Met 2026-12-23.** `training_started_before_logging_out_is_done_at_the_next_login` passes. The building bot reached HQ 4 in 8 simulated hours.

| Item | State | Notes |
|---|---|---|
| HQ, Camp, Barracks: build, upgrade, move | Completed | |
| HQ level sets grid, force size and caps | Completed | Island growing seen in the browser |
| Training | Completed | |
| Client: build menu, building panels, countdowns | Completed | HQ, Barracks and a training job tried in the browser; **Camp, upgrades and moving a building not tried by hand** |

## M5 — Tech tree and all branches
> **Exit:** Research unlocks navy and air; hospital, repair, tech upgrades, special forces and heroes work.
>
> **Met 2026-12-23.** `a_bot_reaches_every_building_and_researches_every_node`: all 13 buildings, all 18 nodes and a unit of every branch on the island. Every run differs, because the server draws a new seed per command: 20 of 20 runs passed, in 3.2 to 11.7 simulated hours against a limit of 24. The first version of this test passed locally by luck and failed in CI (BUG-0003).

| Item | State | Notes |
|---|---|---|
| Tech tree and research | Completed | Research window and one research tried in the browser |
| Navy and air force | Completed | **Buildings not tried by hand** |
| Hospital and Repair Center | Completed | **Not tried by hand** |
| Special forces | Completed | **Conversion not tried by hand** |
| Heroes and the Command Center | Completed | Hiring and leading tried in the browser |
| Combat bonuses in reports | Completed | Replay tested |

## M6 — World map and PvE
> **Exit:** a march sent before a server restart still arrives on time after it; a client never receives an object outside its visible area.

| Item | State | Notes |
|---|---|---|
| World tables, generation and island placement | Pending | FEAT-0001 |
| Populator: pirate camps and resource fields | Pending | FEAT-0002 |
| Visibility and server-side fog | Pending | FEAT-0003 |
| Marches and the march loop | Pending | FEAT-0004 |
| Pirate camps, gathering, recall | Pending | FEAT-0005 |
| WebSocket push | Pending | FEAT-0006 |
| Client: world view | Pending | FEAT-0007 |
| Heroes on marches, march speed research, march slots | Pending | FEAT-0008 |

## M7 — PvP
> **Exit:** two bot players raid each other through a full cycle; every shield rule has a test.

| Item | State | Notes |
|---|---|---|
| Raids, island defence, loot limits | Pending | Filed when M6 is done |
| Shields | Pending | |
| Offline defence and reports | Pending | |

## M8 — Hardening and release
> **Exit:** a small group plays for a week without data loss or a blocking bug.

| Item | State | Notes |
|---|---|---|
| Balance pass with bots | Pending | Findings so far are in `docs/PLAN.md` under M3, M4 and M5 |
| Deployment guide, Docker Compose, TLS, backup and restore | Pending | FEAT-0010 |
| Client errors and reconnect; logging and metrics | Pending | |
| Art pass | Pending | |
