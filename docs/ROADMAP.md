# Neo War — Roadmap

Milestones are thin vertical slices: each one touches shared rules, server and client, and ends with something that can be played or demonstrated. Detailed tasks for the first milestones are in [PLAN.md](PLAN.md).

There are no dates. Sizes are relative (S, M, L) and assume one developer; see [PROPOSAL.md §3](PROPOSAL.md#3-assumptions).

## Overview

| # | Milestone | Size | Ends with |
|---|---|---|---|
| M0 | Foundation | S | Workspace builds; CI is green; server answers a health check against PostgreSQL. |
| M1 | Accounts and admin | M | Admin bootstraps, creates a player; the player logs in from the game client. |
| M2 | Island and merge | L | A player sees their island and merges 16 soldiers, with the server deciding every merge. |
| M3 | Bandits, loot and config | M | A player beats bandit camps and gains loot and XP; the admin retunes numbers live. |
| M4 | HQ, buildings and training | L | A player builds an HQ, a Camp and Barracks, and trains soldiers that finish while offline. |
| M5 | Tech tree and all branches | L | Research unlocks navy and air; hospital, repair, tech upgrades, special forces and heroes work. |
| M6 | World map and PvE | L | A player sees the fogged world, marches on pirates, gathers resources. |
| M7 | PvP | M | Players raid each other; shields and offline defence work. |
| M8 | Hardening and release | M | Deployable, backed up, balanced enough for a first group of players. |

```text
M0 ─ M1 ─ M2 ─ M3 ─ M4 ─ M5 ─ M6 ─ M7 ─ M8
          └── island game complete ──┘
                                └ world ┘
```

The island game (through M5) is complete on its own. M6 and M7 can slip or be cut without breaking it.

## Milestones

### M0 — Foundation

- Cargo workspace with the five crates, pinned dependency versions.
- PostgreSQL for local development; first migration; server connects and serves `/api/health`.
- CI: format, lint, test.

**Exit:** a fresh clone builds and passes CI; the server starts against the local database and answers the health check.

### M1 — Accounts and admin

- Users, sessions, Argon2id, bootstrap admin, forced password change, login rate limit.
- Admin API and admin client: list, create, disable, reset password.
- Game client: login screen, on the desktop and in the browser.
- One session per account: signing in anywhere signs out the previous client.

**Exit:** on an empty database, the admin signs in with the preset credentials, changes the password, creates a player, and that player reaches a logged-in (empty) game screen. A disabled user is refused on the next request.

### M2 — Island and merge

- `PlayerState`, `GameConfig::default()`, `Merge` and `Move` rules in the shared crate.
- Command pipeline with row locking; new players get 16 level-1 soldiers.
- Bevy isometric grid, camera, picking, drag and drop.

**Exit:** merging works end to end; an invalid merge is refused by the server even if the client is bypassed; the level cap stops merging at level 4.

### M3 — Bandits, loot and config

- Combat resolution, battle reports, casualties with base wounded capacity, healing, the reserve.
- Bandit camps, respawn, loot tables, XP and player level.
- Versioned config: admin editing, validation, history, live reload.
- Client: attack flow, battle playback, resource bar, reserve tray.

**Exit:** a player clears their island and watches it respawn; changing a loot value in the admin client changes the next drop without a restart.

### M4 — HQ, buildings and training

- Building placement, construction and upgrade timers, HQ gating, grid growth.
- Camp and Barracks; training queue; lazy `settle`.
- Client: build menu, building panels, countdowns.

**Exit:** a training job started before logging out is complete at next login, with the server having done nothing in between. Tests prove it with the test clock.

### M5 — Tech tree and all branches

- Tech tree: unlock and upgrade nodes, research timer, tree screen.
- Navy and air through the generic branch pattern; counter triangle in combat.
- Hospital, Repair Center, Tech Center, Special Force Center, Command Center and heroes.

**Exit:** starting from a new account, the bot client can reach every building and research every node using only game actions.

### M6 — World map and PvE

- World generation, player island placement, populator.
- Visibility and server-side fog; Communication Center.
- Marches, march loop, pirate camps, gathering, recall.
- WebSocket push; client world view.

**Exit:** a march sent before a server restart still arrives on time after it; a client never receives an object outside its visible area.

### M7 — PvP

- Raids, island defence, loot limits.
- Peace shield, post-defeat shield, shield break on aggression.
- Offline defence and reports on return.

**Exit:** two bot players raid each other through a full cycle; every shield rule has a test.

### M8 — Hardening and release

- Balance pass using bot simulations.
- Deployment guide, Docker Compose file, TLS via reverse proxy, backups and restore drill.
- Error handling and reconnect behaviour in the client; logging and basic metrics.
- First real art pass if art is available.

**Exit:** a small group plays for a week without data loss or a blocking bug.

## After version 1

Not planned in detail. Candidates, roughly by value: guest sandbox (below); alliances and chat; leaderboards; attacking gatherers and scouting; production buildings; events; mobile.

### Guest sandbox

Requested on 2026-12-22, to be built after the world map and NPC opponents exist (M6 at the earliest).

- A visitor can play as a guest without an account made by the admin.
- A guest session lasts exactly 15 minutes. Then the game restarts for that guest and all progress is lost.
- Guests play in a sandbox world that holds no real players, only NPC (AI) players. Nothing a guest does touches the real world.

Open points to settle when it is planned: whether each guest gets a private sandbox or guests share one; how NPC players behave; a limit on concurrent guests.

## Rules for changing the roadmap

- A milestone is done when its exit check passes, not when its tasks are ticked.
- New ideas go to "After version 1" unless they replace something of equal size.
- If a milestone grows beyond its size, split it; do not carry unfinished work silently into the next.
