# Neo War — Proposal

Status: draft for review. Supersedes the root `Proposal.md`; the root `Ideas.md` stays as the original brief.

Related documents:

| Document | Answers |
|---|---|
| [DESIGN.md](DESIGN.md) | How does the game play? Rules, economy, combat, world. |
| [ARCHITECTURE.md](ARCHITECTURE.md) | How is it built? Crates, data, protocol, timers. |
| [ROADMAP.md](ROADMAP.md) | In what order does it get built, and what is "done" for each milestone? |
| [PLAN.md](PLAN.md) | What are the concrete tasks and checks for the first milestones? |

## 1. What Neo War is

Neo War is a persistent, real-time merge-and-conquer strategy game on a private server.

- Each player owns an **isometric island base**. Units stand on a tile grid; dragging two identical units together **merges** them into one stronger unit.
- Players fight bandits on their own island, gather loot, build an HQ, research a **tech tree**, and unlock three military branches: **army, navy, air force**.
- A shared **world map** under **fog of war** holds other players' islands, pirate camps and resource nodes. Players send marches to raid, gather and fight.
- The world **keeps running while a player is offline**: training, construction, research, healing and marches all continue, and an offline player can be attacked.
- An **administrator** provisions every account and tunes the game's rules and numbers live. There is no self-registration.

Everything is written in Rust: one server, one game client, one admin client, sharing one rules library.

## 2. Goals and non-goals

### Goals

1. A complete, playable core loop: merge → fight → loot → build → research → expand to the world map → PvP.
2. A server-authoritative game: the client only sends intents; every rule is checked on the server.
3. Offline progression that costs nothing while the player is away.
4. All balance numbers live in one admin-editable configuration, changeable without redeploying.
5. One shared Rust rules crate, so client previews and server validation cannot drift apart.

### Non-goals (for version 1)

- Self-registration, payments, shops, ads, or any monetisation.
- Alliances, chat, mail, leaderboards, events.
- Mobile builds. (Desktop and browser; see decision Q1.)
- Horizontal scaling. One server process and one database are the target.
- Final art and audio. Version 1 ships with simple art drawn by a script (ADR-059), and no sound.

## 3. Assumptions

These were not stated in the brief. Each one shapes the design, so correct any that are wrong.

| # | Assumption | Consequence if wrong |
|---|---|---|
| A1 | It is a **private server**: tens to a few hundred accounts, all created by the admin. | A larger scale would bring back Redis, sharding and a stricter protocol. |
| A2 | The game client targets **native desktop** (Windows/Linux/macOS) and the **browser** (WASM) from one codebase. | Every client feature has to work in both builds. |
| A3 | One developer, or a very small team, builds it. | Milestones are ordered as thin vertical slices rather than parallel tracks. |
| A4 | Placeholder art is acceptable until the game plays well. | Art would need its own track from the start. |
| A5 | The game is its own design in the merge-strategy genre, not a copy of an existing title's content, names or art. | — |

## 4. The three programs

| Program | Tech | Purpose |
|---|---|---|
| `neowar-server` | Tokio, Axum, SQLx, PostgreSQL | The only authority over game state. HTTP for commands, WebSocket for push events. |
| `neowar-client` | Bevy, bevy_egui | The game: island view, merge grid, tech tree, world map. |
| `neowar-admin` | eframe / egui | Accounts and game configuration. |

Two libraries sit underneath: `neowar-shared` (types, configuration, pure game rules) and `neowar-net` (the HTTP/WebSocket client used by both front ends and by the test bot).

### First-run flow

1. The server starts against an empty database, runs migrations, and creates one admin account from environment variables. That account must change its password at first login.
2. The admin signs in with the admin client, reviews the default game configuration, and creates player accounts.
3. Players sign in with the game client. An admin account can use both clients; it also owns an island like any other player.

## 5. What changed from the original documents

### Kept

- Rust everywhere, in a Cargo workspace with a shared crate.
- Bevy game client, egui admin client, Axum server, PostgreSQL.
- Server-authoritative intents, timestamp-based lazy evaluation, versioned admin-editable configuration.
- Merge-2, counter triangle, capped hospital capacity, peace shield, march-slot limit.

### Changed

| Original | Now | Why |
|---|---|---|
| Redis for timers and volatile state | **Removed.** Timers are timestamps in PostgreSQL. | At the assumed scale one indexed query per second handles all marches, and it survives a restart with no rebuild step. One less service to run. |
| JWT authentication | **Opaque session tokens** stored (hashed) in the database | Simpler, and the admin can disable a user or reset a password with immediate effect. |
| "Protobuf/JSON" | **JSON only** (serde) | Readable in logs and tests. Message volume is small. |
| Everything over WebSocket | **HTTP for commands, WebSocket for server push only** | Request/response is easier to test and retry; the admin client needs no socket at all. |
| Normalised tables for tiles, resources, tech, heroes | **One JSON document per player** for island state; relational tables only for cross-player data (world, marches, reports, users) | The rules become pure functions over one struct, shared with the client. See [ARCHITECTURE.md §4](ARCHITECTURE.md#4-data-model). |
| Hourly resource production with storage caps | **Removed.** | The brief has no production buildings. Income comes from bandits, gathering and raids. See Q3. |
| Stamina bar | **Removed.** | March slots, travel time and wounded units already limit farming. One less system to tune. |
| Navy and air force arrive with the world map (phase 3) | **Arrive with the tech tree** (before the world map) | All three branches share one generic "cap building + capacity building" pattern, so they cost little once army works. |
| Four crates | **Five crates** (adds `neowar-net`) | Client, admin and test bot all need the same API client. |

### Added

- A precise combat model, loot model and unit-level rules ([DESIGN.md](DESIGN.md)).
- A **reserve**: trained and healed units wait off-grid until the player places them, so a full grid never blocks a timer.
- A base wounded capacity before the Hospital exists, so early losses are not all permanent.
- An injectable server clock and a headless bot client, so timer-driven behaviour can be tested quickly.

## 6. Risks

| Risk | Mitigation |
|---|---|
| Bevy and bevy_egui release often and break APIs. | Pin exact versions in the workspace; upgrade deliberately, between milestones. |
| Isometric picking feels wrong on tall sprites. | Pick by projecting the cursor onto the diamond grid mathematically, never by sprite bounds. |
| Balance is unplayable with first-guess numbers. | Every number is configuration; the bot client can simulate progression; the admin can grant resources for testing. |
| The per-player JSON document makes ad-hoc SQL on units awkward. | Accepted. The admin client can inspect a player's state; analytics are out of scope. |
| Config edits break running games. | Config is validated before saving, versioned, and history is kept for rollback. Running timers keep their already-computed end times. |
| Scope: the brief describes a large game. | Milestones each end in something playable; the world map and PvP come last and can be cut without breaking the island game. |

## 7. Decisions on open questions

These were open in the first draft. The defaults below were confirmed on 2026-12-22 and are now decisions.

| # | Question | Decision |
|---|---|---|
| Q1 | Desktop only, or also browser (WASM) or mobile? | Desktop and browser (changed from desktop-only on 2026-12-22). An account has one session: signing in on one client signs out the other. No mobile. |
| Q2 | How many players should one world hold? | Up to a few hundred, on a 256×256 map. |
| Q3 | Should there be passive resource buildings (farm, oil well, mine)? | No. Resources come only from fighting and gathering. |
| Q4 | Which way does the counter triangle run? | Army beats air force, air force beats navy, navy beats army (+25% damage). Configurable. |
| Q5 | How harsh is PvP? | Raids steal a share of gold, food and oil only. Buildings are never destroyed. Losers get a shield. |
| Q6 | Can players change their own password? | Yes. The admin can also reset it. |
| Q7 | Who produces art and sound? | Art: a script in the repository, since 2026-12-27 (ADR-059). Sound: nobody yet. |
