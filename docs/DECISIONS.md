# Decisions (ADR log)

**Last updated:** 2026-12-23

One record per decision a later reader would otherwise have to guess at: a
dependency, a protocol, a storage format, a rule that departs from the design,
something postponed. Numbers are never reused. New records use
[.claude/templates/adr.md](../.claude/templates/adr.md).

**Status** is `Proposed` until the owner approves it, `Accepted` once
approved, `Implemented M<n>` once code lands against it, and
`Superseded by ADR-0NN` when it is replaced — never silently edited.

ADR-001 to ADR-019 were written on 2026-12-23 from decisions already made and
built in M0–M5; their reasoning at the time is in [PLAN.md](PLAN.md) and
[PROPOSAL.md §7](PROPOSAL.md#7-decisions-on-open-questions). Decisions marked
**interim** were made by the developer while building and stand until the
owner says otherwise.

---

## ADR-001 · The server is the only authority

**Status:** Implemented M2

**Context.** A persistent game where players compete cannot trust a client.

**Decision.** Clients send a `Command` (an intention). The server locks the
player's row, settles timers, checks and applies the command with the shared
rules, saves, and returns the new state. It never accepts a result, a price or
a time from a client.

**Consequences.** Every action costs a round trip. The client may preview a
command with the same rules, but only to grey out buttons.

---

## ADR-002 · Rules are pure functions in a shared crate

**Status:** Implemented M2, extended M3

**Context.** The server must decide, the client wants to preview, and tests
want to run without a database.

**Decision.** `neowar-shared` holds `settle`, `check` and `apply`. Time and a
random seed are arguments. No clock, random source, file or network is read
inside the crate.

**Consequences.** The same code runs on the server, on the desktop and in the
browser. A fight can be replayed from its report. The crate must compile for
`wasm32-unknown-unknown`.

---

## ADR-003 · One JSONB document per player

**Status:** Implemented M2

**Context.** An island is read and written as a whole on every command.

**Decision.** `players.state` is one JSONB `PlayerState`. A command is one
transaction on one locked row.

**Consequences.** No joins and trivial consistency. New fields need
`#[serde(default)]` so older documents load. If a document grows past about
100 KB, or rules need unrelated parts at once, a part moves to its own table.

---

## ADR-004 · Timers are settled lazily

**Status:** Implemented M3 · marches differ, see ADR-020

**Context.** Construction, training, healing, research and camp respawns
finish at a known time, mostly while the player is offline.

**Decision.** Nothing runs in the background for a single island. `settle`
brings a state up to date whenever it is read or a command arrives.

**Consequences.** An idle player costs nothing. Anything another player can
see (a march, from M6) cannot work this way.

---

## ADR-005 · Every tunable number lives in a versioned `GameConfig`

**Status:** Implemented M2, live editing M3

**Decision.** Costs, times, stats, loot, the tech tree and hero templates are
data in `GameConfig`, stored in `game_configs` with a version, validated as a
whole on save, and swapped in memory. Clients see `config_version` in every
state response and fetch the config again when it changes.

**Consequences.** Balance changes need no rebuild. Validation must reject
anything that could divide by zero, loop, or make something free.

---

## ADR-006 · The admin edits the config as JSON text

**Status:** Implemented M3 · interim

**Context.** Typed forms per config section were planned.

**Decision.** The admin client shows the whole config as JSON, checked on
save, with history and "load an old version" for rollback.

**Consequences.** Every number is editable with little code. Editing JSON is
error-prone; revisit if it proves so.

---

## ADR-007 · Opaque session tokens, Argon2id, one session per account

**Status:** Implemented M1 · Accepted (owner, 2026-12-22)

**Decision.** Passwords are hashed with Argon2id. A session token is random
and only its SHA-256 is stored. `sessions.user_id` is unique: signing in
replaces the previous session, so a second client signs the first one out.

**Consequences.** No token can be forged or decoded. A player cannot run two
clients at once on one account. The game client asks `/api/me` every five
seconds to notice it was replaced.

---

## ADR-008 · Accounts are made by the admin

**Status:** Implemented M1 · Accepted (owner, 2026-12-22)

**Decision.** There is no self-registration. The first admin is created from
environment variables when `users` is empty. A new or reset password must be
changed at first sign-in. An admin cannot disable or demote themselves.

**Consequences.** The world holds only invited players. A guest mode is a
separate, later feature (FEAT-0009).

---

## ADR-009 · The game client runs on the desktop and in the browser

**Status:** Implemented M1 · Accepted (owner, 2026-12-22)

**Decision.** One Bevy and egui client, built natively and for
`wasm32-unknown-unknown`. `neowar-net` uses `ehttp` so one HTTP layer serves
both. The server serves the browser build from `web/`, with a precompressed
copy of the wasm file.

**Consequences.** The gate lints the client for both targets. The browser
build takes about five minutes and is 52 MB (10 MB gzipped); shrinking it
further (`wasm-opt`) waits for M8. No mobile.

---

## ADR-010 · Bevy and bevy_egui are pinned exactly

**Status:** Implemented M1

**Decision.** `bevy` `=0.20.1` and `bevy_egui` `=0.43.2`, declared once in
`[workspace.dependencies]`. They are not upgraded in the middle of a
milestone.

---

## ADR-011 · Combat is deterministic from a seed, and reports replay

**Status:** Implemented M3, extended M5

**Decision.** The server draws a seed per command. `combat::resolve_with`
takes both forces, both sides' bonuses, the config and the seed. The battle
report stores the seed and the bonuses; `BattleReport::replay` must reproduce
it exactly, and a test asserts it. Config JSON is read with exact float
parsing for this reason.

**Consequences.** A disputed fight can be checked. Anything that affects a
fight must be in the report.

---

## ADR-012 · Counter triangle and resources

**Status:** Accepted (owner, 2026-12-22) · triangle Implemented M3

**Decision.** Army beats air force, air force beats navy, navy beats army, by
+25% damage, configurable. Resources come only from fighting and gathering;
there are no passive production buildings.

---

## ADR-013 · The first construction of a building needs no build tools

**Status:** Implemented M4 · interim, departs from the design

**Context.** The design says building and upgrading both cost build tools.
Build tools are a random drop.

**Decision.** Only upgrades cost build tools.

**Consequences.** A new player cannot be blocked from their first HQ by bad
luck. `docs/DESIGN.md` §4 was updated.

---

## ADR-014 · The island grows from the centre

**Status:** Implemented M4

**Decision.** When the HQ finishes a level the grid grows on every side and
everything shifts inward by the same amount. A building stores its own size,
so a later config change does not reshape buildings that already stand.

---

## ADR-015 · Research gates every building but the HQ

**Status:** Implemented M5

**Decision.** A building named by a tech node cannot be built until that node
is researched. A node may only require nodes listed before it in the config,
which makes cycles impossible and is checked on save. Upgrade nodes cannot
pass the Tech Center's level.

**Consequences.** Replaces M4's stopgap, where the HQ alone unlocked the Camp
and Barracks.

---

## ADR-016 · One hero leads all attacks until marches exist

**Status:** Implemented M5 · interim, departs from the design

**Context.** The design assigns a hero to a march or stations it at base.
There are no marches before M6.

**Decision.** The player picks one leader whose bonuses apply to island
attacks; every hero's training bonus applies at base. The first hero hired
leads by default.

**Consequences.** To be revisited in M6 (FEAT-0008).

---

## ADR-017 · March speed research and the Communication Center's effect wait for M6

**Status:** Implemented M5 · interim

**Decision.** The march-speed tech node in the design is left out, and the
Communication Center can be built and upgraded but does nothing, until the
world map and marches exist (FEAT-0003, FEAT-0008).

---

## ADR-018 · An island from an older schema is replaced

**Status:** Implemented M3 · interim, before the first release only

**Decision.** If a stored island's `schema_version` is lower than the
build's, it is replaced by a new island at the next load. Since M4 new fields
have had defaults instead, and no reset has been needed.

**Consequences.** Not acceptable once real players exist (CR-0002).

---

## ADR-019 · PvP takes resources, never buildings

**Status:** Accepted (owner, 2026-12-22) · to be built in M7

**Decision.** A raid steals a share of gold, food and oil only. Buildings are
never destroyed. The loser gets a shield.

---

## ADR-020 · Marches are rows driven by a server loop

**Status:** Proposed · **Milestone:** M6

**Context.** A march is seen by other players and must arrive on time across
a server restart; lazy settling (ADR-004) cannot do that.

**Decision.** As `docs/ARCHITECTURE.md` §5 describes: `marches` rows with an
arrival time, a loop that picks up due rows with `SKIP LOCKED`, and a
WebSocket hub that pushes events to the players who can see them.

**Consequences.** The first background work in the server. To be confirmed
when M6 is planned.
