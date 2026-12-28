# Decisions (ADR log)

**Last updated:** 2026-12-24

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
separate, later feature (FEAT-0009; built as ADR-047, in a world of its own).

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

**Consequences.** Revisited in M6: see ADR-026.

---

## ADR-017 · March speed research and the Communication Center's effect wait for M6

**Status:** Implemented M5 · interim

**Decision.** The march-speed tech node in the design is left out, and the
Communication Center can be built and upgraded but does nothing, until the
world map and marches exist (FEAT-0003, FEAT-0008).

---

## ADR-018 · An island from an older schema is replaced

**Status:** Superseded by ADR-028 (M8)

**Decision.** If a stored island's `schema_version` is lower than the
build's, it is replaced by a new island at the next load. Since M4 new fields
have had defaults instead, and no reset has been needed.

**Consequences.** Not acceptable once real players exist (CR-0002).

---

## ADR-019 · PvP takes resources, never buildings

**Status:** Implemented M7 (accepted by the owner, 2026-12-22)

**Decision.** A raid steals a share of gold, food and oil only. Buildings are
never destroyed. The loser gets a shield.

---

## ADR-020 · Marches are rows driven by a server loop

**Status:** Implemented M6 (rows and loop) · the WebSocket hub follows in FEAT-0006

**Context.** A march is seen by other players and must arrive on time across
a server restart; lazy settling (ADR-004) cannot do that.

**Decision.** As `docs/ARCHITECTURE.md` §5 describes: `marches` rows with an
arrival time, a loop that picks up due rows with `SKIP LOCKED`, and a
WebSocket hub that pushes events to the players who can see them.

**Consequences.** The first background work in the server. As built: a
march's event is dated at the moment it was due, not when the loop got to
it, so downtime delays nothing that follows. Locks are taken in one order —
march row, owner's player row, world object — by the loop and by recall
alike. The tests run a pass by hand; only the real server starts the timers.

---

## ADR-021 · Another player's march is shown only as the point where it is

**Status:** Implemented M6 · interim

**Context.** A march moves in a straight line, so its two ends tell where an
island and its target are. Either may lie in the viewer's fog, and the exit
check of M6 forbids sending anything outside the visible area.

**Decision.** The owner gets the whole march (ends, times, mission, cargo).
Anyone else who can see it gets its current position only, with no mission,
target or cargo; it moves when the view is fetched again.

**Consequences.** A foreign march cannot be animated between fetches. To be
revisited in M7, where an incoming raid has to be shown.

---

## ADR-022 · A march's units stay in the island; the march row is deleted when it is home

**Status:** Implemented M6 · departs from the table in `docs/ARCHITECTURE.md` §4

**Context.** The architecture gave `marches` a `force` column and `world_objects`
a `data` JSON column.

**Decision.** Units on a march stay in `PlayerState` with the march's id (the
design says they stay on their tiles), so the row has no `force`. The row is
deleted when the march is home rather than kept as `done`. `world_objects` has
typed columns (`level`, `node`, `amount`, `occupied_by`) instead of JSON.
The player gains XP at the fight; the loot is the march's cargo until it is
home. A march that loses every unit ends where it fought.

**Consequences.** Slots, casualties and carrying capacity are pure rules over
one state. A raid in M7 reads the attacker's island for its force.

---

## ADR-023 · Islands are placed uniformly at random

**Status:** Superseded by ADR-061

**Decision.** A new island goes on a random free cell at least
`island_spacing` from every other island. Nothing pulls players together.

**Consequences.** On a 256×256 map with a view of 8 cells, a handful of
players will almost never see each other. M7 (raids) needs them closer:
place new islands near existing ones, or shrink the map.

---

## ADR-024 · A march can also be recalled while it gathers

**Status:** Implemented M6 · extends the design

**Context.** The design allows a recall only on the way out; the ledger item
asked for a recalled gatherer to bring what it had.

**Decision.** Recalling a gathering march ends the gathering at that moment:
it leaves with what it gathered so far and the field is free again. A
returning march cannot be recalled.

---

## ADR-025 · A push event is a name, with no data

**Status:** Implemented M6 · narrows the architecture

**Context.** The architecture listed events that described what changed
(`MarchUpdated`, `WorldObjectChanged`). Each would have been a second place
where the fog must be applied, and a second shape of the same data to keep
equal to the view route.

**Decision.** There are four events — `state_changed`, `world_changed`,
`battle_report`, `config_changed` — and none carries anything. The client
answers one by fetching the route it already uses. `world_changed` is sent
only to connected players whose sight contains the place. `neowar-net`
gains the `ewebsock` crate for the connection, on the desktop and in the
browser.

**Consequences.** The fog is enforced in one function. A burst of changes
costs a fetch each; the client fetches the view at most once at a time, and
also every five seconds while the map is open, so a lost event heals itself.
`ewebsock` is built without TLS: a desktop client cannot open `wss://` until
its `tls` feature is turned on, which belongs to deployment (FEAT-0010). A
browser is not affected.

---

## ADR-026 · A march may take one hero; the leader stays

**Status:** Implemented M6 · settles ADR-016 · the owner was offered three
options on 2026-12-23 and did not pick, so the recommended one stands

**Context.** The design assigns a hero to a march or stations it at base.
M5 had one leader for every island attack.

**Decision.** A march order may name one hero who is not already away. That
hero's bonuses apply to the march's fight and speed, the hero gains the XP
of a won fight, and is free again when the march is home. A march without a
hero gets no hero bonus. The M5 leader still leads attacks on the island's
own bandit camps, unless out on a march.

**Consequences.** Every hero's training bonus still applies while the hero
is away, as in M5; whether an absent hero should train is left for M8.

---

## ADR-027 · How a raid is resolved where the design is silent

**Status:** Implemented M7 · interim · the owner has not been asked

**Context.** The design gives the loot share, the shields and who defends.
It does not say where the shield is stored, when the loot moves, whether a
raid gives XP, or what happens when a shield appears while a raid is on
its way.

**Decision.**
- The shield is `shield_until` in the island's state, so the shield rules
  are pure and tested in `neowar-shared`. The architecture had planned a
  column; the map reads the field from the state instead.
- Any shield, peace or post-defeat, ends when its owner orders a raid. A
  refused order ends nothing.
- A raid is checked for a shield when ordered and again when it arrives;
  one that arrives at a shielded island turns home without a fight.
- The loot is a share of each of gold, food and oil, scaled down together
  to what the surviving raiders can carry. It leaves the defender at the
  fight and is the raider's when the march is home.
- A raid gives no XP to either side.
- Every idle unit on the island defends, with the island's leader if at
  base. An island with no idle units loses without a round.
- The defender's state counts raids not yet read; opening the reports
  clears it with a `ReadReports` command.
- An island replaced because it came from an older build (ADR-018) starts
  under a new peace shield.

**Consequences.** A player can be raided again and again by a stronger
neighbour once each shield ends; whether that is too harsh is for M8.
A lost defence can wipe out every idle unit (70% wounded while the
hospital has room). Two players of the same age cannot raid each other
for 48 hours. The M7 exit bots are given an HQ and stronger units in
stored state, then use only game commands: reaching an HQ by commands
alone is M4's exit check and takes simulated hours.

---

## ADR-028 · An island from an older schema is migrated

**Status:** Implemented M8 · supersedes ADR-018

**Decision.** `PlayerState::from_stored` reads an island as stored and
brings an older one forward; the server saves it in the new shape at that
load. Nothing a player owned is dropped. An island that cannot be read is
an error, never a reason to hand out a new one. Schema 1 (M2) gains what
schema 2 added as a new island has it; a unit standing where a bandit camp
now is moves to the reserve.

**Consequences.** A change that serde defaults cannot cover raises
`SCHEMA_VERSION` and adds a step here, with a stored island of the old
shape as its test. ADR-027's line about a replaced island getting a new
peace shield no longer applies: no island is replaced.

---

## ADR-029 · A trusted proxy is named by address or network

**Status:** Implemented M8 · interim

**Decision.** `NEOWAR_TRUSTED_PROXY` is where the reverse proxy connects
from: one address, or a network in CIDR form. Only for a connection from
there is `X-Forwarded-For` read, and only its last entry, which that proxy
wrote. Unset, the header is ignored. The address is used for the login
limit only.

**Consequences.** In the compose stack the proxy's address on
`docker_app_net` can change, so the subnet is named; any container on that
network could then forge the header, which is accepted for a network of the
owner's own services. One hop only: the edge here is Cloudflare tunnel →
Caddy → server, and Caddy must itself put the player's address
(`CF-Connecting-IP`) in the header, or every player shares one limit.

## ADR-030 · What the server logs for a request and a march

**Status:** Implemented M8 · interim

**Context.** The architecture asks for a request id per HTTP call and a
march id per march-loop step, and says no more. What numbers the owner wants
measured is still open (FEAT-0017).

**Decision.** Every HTTP call gives one line when it ends: method, path,
status and milliseconds, under a `request` span whose id counts up from 1
since the server started. Only the method and the path are logged, never a
query string, a header or a body. The health check is logged at debug level
only. Every resolved march step gives one line under a `march` span with the
march's id and its owner's. The id is not sent back to the client.

**Consequences.** A request id repeats after a restart; the time on the line
tells them apart. With no metrics yet, load and slow calls are read from
these lines. A client cannot quote an id when reporting a problem; returning
it in a header is a small change if that is wanted.

## ADR-031 · Buildings and research also cost food

**Status:** Implemented M8 · approved by the owner on 2026-12-24

**Context.** From M5 the exit bot ended each run with almost no gold and
7,900 to 9,600 food at hour four: bandits pay gold, food and oil at about
5 : 4 : 1.5, but only army training and healing used food, while buildings
and research took gold and oil.

**Decision.** In the default config a building costs half as much food as
gold at every level, an unlock node the same, and an upgrade node 100 food
at its first level. Gold and oil prices stay as they were.

**Consequences.** Measured with the M5 bot: food held at hour four falls to
2,900–4,100, and the time to reach everything stays where it was (4.7–7.6
hours in four runs, against 4.2–13.1 in nine). A new player needs 75 food
for the HQ, which the first bandit camps give. Only a new database gets the
new defaults; a server with a stored config keeps it until an admin saves
the new numbers. Not changed, and still open: the luck in tech crates and
build tools, oil piling up late, and how much a lost defence costs.

## ADR-032 · The server's numbers are read on an admin screen

**Status:** Implemented M8 · where they are read was the owner's choice on 2026-12-24; which numbers is interim

**Context.** The roadmap asks for basic metrics. The owner chose an admin
screen over a metrics endpoint or the log alone.

**Decision.** `GET /api/admin/metrics`, for admins only, gives two kinds of
number. Read from the database when asked: accounts, disabled accounts,
marches on the map. Kept in memory since the server started: API calls
answered (the health check left out), how many were refused (4xx) and how
many failed in the server (5xx), their time added up, march steps resolved
and passes of the march loop that failed. Players connected is the number
of push connections. The admin client shows them on a Server tab, fetched
when the tab is opened and on Refresh.

**Consequences.** The counts start again at zero with every deploy; there
is no history and no chart. With more than one server each would count its
own. Nothing here names a player or shows what a call held.

## ADR-033 · A training queue of five per branch

**Status:** Implemented M8 · what the five counts is superseded by ADR-038

**Context.** A branch could train only as many units as its capacity
buildings have places, and a further order was refused until one finished.
The owner asked that up to five units can be queued.

**Decision.** `training.queue` (5) is how many units of one branch can be
ordered at a time, counting those in training and those waiting. A branch
with more places than that still fills every place. An order is paid when
it is made, and its start and finish are fixed then: it starts when the
first place comes free, so the queue runs in order and nothing has to
happen in between for it to finish on time.

**Consequences.** With one place the five train one after another; with
five places or more the queue adds nothing. A place gained while orders
wait (an upgraded Barracks) does not bring them forward. An order cannot be
cancelled, as before. A queue of 0 gives the old behaviour.

## ADR-034 · "Stay signed in" keeps the session, not the password

**Status:** Implemented M8 · the owner's choice on 2026-12-24

**Context.** The owner asked that the game can remember the login and the
password. A password kept on the device would sit there readable.

**Decision.** With "Stay signed in" ticked, the browser client keeps the
username and the session token in the browser's local storage. At the next
visit it asks the server whether the session stands. The password is never
stored. Signing out, signing in somewhere else, or the session's end after
seven days forgets it. The desktop client keeps nothing: several run side
by side, each signed in as someone else.

**Consequences.** Whoever can read the browser's storage on that device
can play as that player until the session ends; they cannot learn the
password. After seven days the password is asked for again.

## ADR-035 · A trained unit takes a tile by its building

**Status:** Implemented M8 · interim: the owner asked on 2026-12-24 that a trained unit occupies space on the island or in its building; where it stands and what happens on a full island were decided while building

**Context.** A trained unit went to the reserve and did nothing until the
player placed it. The design gave the reason: a full grid must never block
a training timer.

**Decision.** When training finishes, the unit takes the free tile nearest
its branch's capacity building (the first one built), nearer rows first
among equals. With no free tile it goes to the reserve as before, which is
the "in the camp, dock, hangar" of the request: kept until there is room.
Healed units still go to the reserve.

**Consequences.** The choice of tile is a pure function of the island, so
the client's preview and the server agree. Trained units defend against a
raid at once. A unit that went to the reserve on a full island stays there
until the player places it; it does not walk out when a tile comes free.

## ADR-036 · The Mint: gold every minute, without research or a cap

**Status:** Implemented M8 · the owner asked for the building on 2026-12-24; its numbers and limits are interim

**Context.** Version 1 had no passive production: gold came from fights,
gathering and raids. The owner asked for a building "like a mint" that
makes gold per minute.

**Decision.** One Mint per island, built like any other building once the
HQ stands, with no research before it. It pays
`buildings.mint_gold_per_minute` (5) for each of its levels for every whole
minute, at the level it had during that minute, and also while the player
is away: the gold is worked out when the island is next read, like every
other timer. There is no cap on what it pays. A stored config from before
the Mint reads the default spec and rate.

**Consequences.** A player who stays away a month comes back to a month of
gold, which a raider can take. The tech tree of a stored config has no node
for the Mint, which is why it waits for none. The client asks for the
island once a minute while a Mint stands, to show the gold.

## ADR-037 · One order can raise a training building or the Mint several levels

**Status:** Implemented M8 · the owner's choice on 2026-12-24

**Context.** An upgrade adds one level and the builder is then busy. The
owner asked that some buildings can be upgraded up to the level limit when
there are resources for it.

**Decision.** `upgrade_max` on a Barracks, Dock, Hangar or Mint adds as
many levels as the HQ's level allows and the player can pay: gold, food,
oil and build tools are the sum of the single upgrades and are paid at
once, and the time is the sum of their times. Other buildings refuse it.
With nothing but one level possible it is the ordinary upgrade.

**Consequences.** It is the one construction for all that time, and the
levels all arrive at the end, not one by one. An order cannot be cancelled.

## ADR-038 · The training queue belongs to the building

**Status:** Implemented M8 · the owner's correction on 2026-12-24

**Context.** ADR-033 counted the five orders for a whole branch, and the
places of every Barracks together. The owner said the queue is per
building.

**Decision.** An order is made in one training building. That building
trains as many at once as its own level and holds up to `training.queue`
orders of its own, in training and waiting. An order that names no
building (an older client, a script) goes to the building of its branch
with the fewest orders. The unit stands by the building it came from.

**Consequences.** A second Barracks is a second queue of five. An order
stored before this has no building and counts for the first one of its
branch. The rest of ADR-033 stands: paid when ordered, times fixed then,
no cancelling.

## ADR-039 · A wounded unit keeps its tile

**Status:** Implemented M8 · the owner's request on 2026-12-24

**Context.** A wounded unit left the grid for a pool and, once healed,
waited in the reserve to be placed again. The owner asked that it still
occupies its space and only cannot be used.

**Decision.** A unit lost as wounded keeps the tile it stood on. Nothing
else can stand or be built there, and the unit is not a unit for any
command: it cannot move, merge, attack, march or defend. Healed, it stands
on that tile again. The Hospital and Repair Center still limit how many
can be wounded at once; those beyond die and free their tiles.

**Consequences.** Losses no longer make room on the island; a player with
many wounded has less space until they heal. The reserve now only takes a
trained unit that found no free tile, and the wounded of an island stored
before this.

## ADR-040 · Marches ten times faster (interim)

**Status:** Implemented M8 · interim · the owner's request on 2026-12-24

**Context.** The army crossed one cell of the world map a minute, so a
target fifteen cells away was half an hour there and back. The owner found
that too long and gave no figure.

**Decision.** The default `world.march_speed` is ten times what it was:
600, 900 and 1,800 cells an hour for army, navy and air. Fifteen cells
take the army a minute and a half. The ratios between branches, and the
bonuses of heroes and research, are unchanged.

**Consequences.** Raids arrive quickly, so there is less time to react to
one; M8's balance pass should look at it. A server that already stored a
config keeps its speeds until an admin saves the new ones.

## ADR-041 · Building takes no time

**Status:** Implemented M8 · the owner's request on 2026-12-24

**Context.** A building or an upgrade took from a minute to hours, one at
a time. The owner asked to skip that timer for every building: with the
resources, it is built immediately. Training and research keep theirs.

**Decision.** `Build`, `Upgrade` and `UpgradeMax` finish in the command
that pays for them. Nothing else about them changed: the price, the build
tools, the HQ level limit, the research a building waits for. Work that a
stored island had under way still ends at its own time.

**Consequences.** The one-builder rule no longer limits anything, and
progress is paced by resources, build tools, the player level the HQ
needs, and research. `buildings.specs[].base_seconds` is unused; it stays
in the config so stored ones load, for M8 to remove or reuse. The bots'
times to reach each milestone in `docs/PLAN.md` were measured with build
times and are now too long. Healing still takes time; it was not asked
about.

## ADR-042 · Desktop releases by tag, updating from the forge they came from

**Status:** Implemented after M8's deployment · the owner's choices on 2026-12-24 and 2026-12-25

**Context.** The owner asked for released builds of the desktop client
that update themselves from the game's settings, a GitHub download from
GitHub and a Forgejo download from Forgejo, in the way of the sibling
projects `flex-taskbar`, `omni-toaster` and `hyper-stack`. Asked, the owner
chose: Windows only for now; a download verified by its checksum; a
release made by pushing a version tag, not by every push; a check at each
start with nothing installed until the player clicks; and a server that
refuses a client older than it expects.

**Decision.**

- A tag `v<version>`, equal to the workspace version in `Cargo.toml`,
  starts `release.yml` on each forge. Each builds
  `neowar-client-windows-x64.exe` with its own repository address baked in
  (`NEOWAR_RELEASE_REPO`) and publishes it with `SHA256SUMS.txt`. Pushes to
  `main` still deploy only the server.
- The client asks its forge for the latest release once at start, and
  again on "Check for updates" in the new Settings window. A release is
  taken only when its tag is a higher version and both files are downloads
  of that same repository. On "Update", the game is downloaded, its SHA-256
  compared with the published one, and only then put in place: the running
  program is renamed to `.exe.old`, the new one takes its name and is
  started, and the next start removes the old file. Any failure leaves the
  running version where it was.
- Every request from a client carries `x-neowar-client-version`. The
  server holds one constant, `version::MIN_CLIENT`, and answers an older
  client with HTTP 426 `client_too_old`. A caller naming no version is let
  through: the header protects an honest old client from misreading new
  answers, and is no security check.
- The updater is not built for the browser, which always runs the server's
  own build.

**Consequences.** The checksum comes from the same release as the game, so
it catches a broken or cut-off download, not a forge or an account that was
taken over; `omni-toaster`'s signed manifest would, at the price of a key
the owner creates and keeps. That stays open. A release build is not put
through the gate again: tag a commit that CI has passed. `MIN_CLIENT` is
raised by hand, in the release that needs it, and the server must be
deployed with a client release already published, or players are told to
update to something that is not there yet. macOS and Linux builds have a
Settings window that says where to download the next version.

## ADR-043 · A new balance replaces a server's stored config

**Status:** Implemented M8 · interim · 2026-12-25

**Context.** New defaults reached only a new database: a server that had
stored a config kept its numbers until an admin saved the new ones by hand.
The faster marches (ADR-040) and the food prices (ADR-031) never reached
the live game that way, and the owner asked again why marches were still
slow.

**Decision.** `GameConfig` carries `balance`, the number of the set of
defaults it started from (0 in configs stored before). The build has
`config::BALANCE`. At start, when the newest stored config is behind it,
the server stores `GameConfig::default()` as the next version and uses it.

**Consequences.** Raising `BALANCE` in a commit is a decision to overwrite
what an admin tuned on every server; the older versions stay in
`game_configs` and in the admin client's history, but nothing merges them.
Leave `BALANCE` alone for a default that only new servers should get. An
admin who brings back a version from before the change will see it
replaced again at the next start, unless they save it with the current
`balance`. Running timers keep their end times. A merge of an admin's own
changes with new defaults is not built.

## ADR-044 · Balance by level, second pass

**Status:** Implemented M8 · interim · 2026-12-25

**Context.** The owner asked for the Mint to make gold every second and for
production, training, marches and loot to be balanced across levels.
Looking at the defaults by level: training and unit strength already
scale together (twice the price and time, 2.2 times the strength, the
same as merging two); loot did not. Pirates of level 10 hold a force that
costs 1.18 million to train and paid about 4,000; the chance of a rare
drop was the same at every level; a field gave one coin a second whatever
marched to it; an upgrade node doubled in price for the same 5%.

**Decision.** Numbers only, in the default config:

- The Mint is paid by the second at `buildings.mint_gold_per_second` for
  each level, a fraction: 0.25. A part of a coin stays as unpaid time.
  At one coin a second for each level the M5 bot showed gold piling up
  (48,000 after five hours) with food at zero, and two runs in four never
  finished; at 0.25 with the loot below, eight runs in eight finished in
  2.9 to 4.0 simulated hours with gold spent and a small food surplus.
- Loot is a share of the training cost of the force beaten: 20–30% gold,
  20–30% food (was 15–25%: the Mint makes gold, nothing on the island
  makes food), 5–10% oil. Bandit camps of levels 1 to 6 pay what they did
  in gold and oil; pirates pay half as much again and scale with their
  force.
- Rare drops rise with the camp's level, from the old chance at level 1.
- `tech.level_factor` 2.0 → 1.6.
- Fields: twice the amount, four times the rate, and a unit carries 400 a
  level (was 200).
- Left as they were: unit growth, training price and time, building
  prices, healing, XP, heroes, raids, the bandits' 30 minutes, and the
  march speeds of ADR-040, which now reach the live server (ADR-043).

**Consequences.** Measured only by the island bots; nobody has played it.
Still flat while everything else grows: XP for a fight, what a field gives
a second whoever gathers, and the one build tool a win can drop, against
upgrades that need one more for each level. Those need rule changes, not
numbers, and are the owner's to ask for.

## ADR-045 · A unit in training keeps its tile

**Status:** Implemented M8 · interim · the owner's request on 2026-12-25

**Context.** A trained unit took a tile only when it was done (ADR-035).
The owner asked that it occupy its space first, with a sign that it is in
training.

**Decision.** An order keeps the free tile nearest its building in
`Training::tile`; `tile_free` and `area_free` treat it as taken, and the
finished unit stands there. Every order keeps one, also those waiting
their turn. An order made on a full island keeps none and behaves as
before. The client draws the tile in the branch's colour, faded, with the
time left.

**Consequences.** Five orders take five tiles at once, so a crowded island
fills sooner. A kept tile cannot be moved or given up; an order cannot be
cancelled. Orders stored before this have no tile and land as before.

## ADR-046 · Oil level with food, and fields that fill up again

**Status:** Implemented M8 · interim · the owner's requests on 2026-12-25

**Context.** After the second balance pass the owner found oil short and
asked why oil fields were not level with food fields, then asked for gold,
food and oil fields to be refreshed on an interval, "15 minutes or any
value that you think is balance". ADR-044 had kept oil's lower ratio
because oil piled up in the island bot, which trains almost no navy or
air force and so never spends it.

**Decision.**

- Oil fields match food and gold fields in number (400), amount
  (4,000–12,000) and rate (4 a second). Loot pays 10–15% of a force's
  training cost in oil (was 5–10%). `BALANCE` is 2, so the live server
  takes these defaults at the deploy (ADR-043).
- `world.node_refresh_minutes`, 15: at each interval the populator fills
  every gold, food and oil node that no march occupies to a new amount
  from its range, never less than it holds. Gems and pearls are not
  refilled. A field in use is left alone, so a gatherer cannot sit on an
  endless field. The time of the last refill lives in memory.

**Consequences.** A field near an island is now as good as endless between
visits, so what limits gathering is march slots and carry capacity, by
design: a march needs 17 to 50 minutes to empty a field. An island that
trains only army units will pile oil up. A restart delays the next refill
by up to an interval. If fields prove too generous, raise the minutes or
set them to 0 in the admin client; no rebuild is needed.

## ADR-047 · The guest sandbox is a second schema, with computer players that play by commands

**Status:** Implemented M8 · interim · the owner's choices on 2026-12-25

**Context.** A visitor should be able to try the game without an account,
for exactly 15 minutes, in a world with no real players, and nothing done
there may touch the real world. Three points were open. The owner chose:
one sandbox shared by all guests, computer players that act, and 20
guests at once.

**Decision.**

- **A second schema, not a second kind of row.** The sandbox is the same
  migrations run again in the schema `sandbox`, and a second `AppState`
  whose pool has that schema as its whole search path. The router mounts
  the same API under `/sandbox` on that state. No query was changed and
  none names a schema, so there is no filter to forget: a sandbox request
  cannot reach a real row. The live config and the clock are shared, so a
  guest plays the real game's numbers.
- **Guests.** `POST /sandbox/api/auth/guest` makes an account `guest_…`
  with an island that has no peace shield and a session of
  `sandbox.guest_minutes`. When the session ends the account is nobody at
  once; the next pass, or the next guest start, deletes it, and the
  foreign keys take its island, marches and reports with it. The client
  then starts a new game. A guest cannot raid a guest.
- **Computer players.** `sandbox.npc_players` accounts `npc_…`. Every 15
  seconds each one plays a turn by calling the same handlers a client
  calls: place, merge, fight bandits it beats without losses, heal,
  research, build, upgrade, train; then, with no march out, it raids the
  nearest guest in sight who has played `npc_raid_after_minutes`, or else
  gathers from the nearest field. It keeps no shield. After
  `npc_reset_minutes` it starts again from nothing; the first ones are
  given ages spread over that interval.

**Consequences.** Every rule the server checks for a player holds for a
computer player, and a guest sees no special case. The sandbox costs a
second map (a thousand pirate camps, twelve hundred fields), five more
database connections and a turn of each computer player four times a
minute. A guest who is raided keeps the defeat shield for the rest of the
game, so it happens once. A backup holds the sandbox schema too. The
isolation rests on the search path: a query that named `public.` would
break it (GOTCHAS). Not built: a guest game that survives a page reload,
computer players that attack pirates or each other, a private sandbox per
guest.

## ADR-048 · Fields in sight of every island, and a restart that refreshes

**Status:** Implemented M8 · interim · the owner's requests on 2026-12-25

**Context.** After ADR-046 and BUG-0010 the owner still saw no oil. Fields
are scattered at random over 65,536 cells; 400 of a kind put 1.2 in an
island's starting sight on average, and none at all for about three
islands in ten. The owner also asked that a restart refresh the fields
and the bandits.

**Decision.**

- `world.fields_near_island`, 2: each pass of the populator adds what an
  island lacks of gold, food and oil within `vision_radius`, on top of the
  configured counts. Raising the counts instead would have needed several
  times as many fields to make an empty view rare.
- At its start the server fills every field that refills and brings back
  every beaten bandit camp on every island.

**Consequences.** No island is without the three resources, and since an
emptied field stays (BUG-0010) it keeps them. The map holds somewhat more
fields than the counts say. Every deploy is a restart: it hands every
player full fields and fresh bandit camps, which is worth a few fights of
XP and loot each time. If that proves too generous with frequent deploys,
drop the bandit part.

## ADR-049 · The client works out what just finished

**Status:** Implemented M8 · interim · the owner's request on 2026-12-25

**Context.** The owner asked for a strip that says what just happened:
training completed, a battle ended, a gathering march returned. The server
pushes only "your state changed" and "you have a report"; it does not say
what changed.

**Decision.** The client compares each state it receives with the one it
had: training and research that were due by the server's time and are gone
are completed, a march that is gone has come home, and a battle that
arrives is won or lost. Nothing is added to the protocol.

**Consequences.** No server change and nothing new to keep compatible. The
strip is only a notice: it decides nothing. It cannot say which march came
home or what it carried, and it says nothing about what finished while the
player was away. If that is wanted, the server should send named events.

## ADR-050 · Loot: some of everything, rarity in the amount

**Status:** Implemented M8 · interim · the owner's request on 2026-12-25

**Context.** A victory gave gold, food and oil, and by chance one build
tool, one tech crate, a few gems or pearls. The owner asked that every
fight against bandits or pirates give all seven, with rarity deciding how
much.

**Decision.** A loot table gets a range of build tools and of tech crates
that is always given. In the default tables these ranges, and those of
gems and pearls (now certain), start at exactly one and their most grows
with the camp's level, slower the rarer the thing. The old chances stay in
the config as "one more" and are zero by default. `BALANCE` is 3.

**Consequences.** Build tools and tech crates stop being a matter of luck,
which removes the stalls the M5 bot sometimes waited through. Gems and
pearls arrive far faster than before: whatever is later priced in them
must be priced with that in mind, and M8's tuning should look at it.

## ADR-051 · God Mode in the game client

**Status:** Implemented M8 · the owner's request on 2026-12-25

**Context.** Everything an admin could do lived in the admin client. The
owner asked for a God Mode button in the game for admins: change the
settings, and set what any player, themselves included, owns.

**Decision.** The game client shows the button to a signed-in admin and
calls the admin routes the admin client uses. One route is new,
`PUT /api/admin/players/{id}/resources`, because a grant can only add. The
settings are edited as the whole config in text, as in the admin client.

**Consequences.** No new authority: every one of these requests is checked
for the admin role by the server, and a player who calls them is refused.
An admin now plays with the power to give themselves anything, on the live
world as well; that is the owner's choice. The two clients share the
config editor's idea but not its code.

## ADR-052 · God Mode sets progress the rules would not allow

**Status:** Implemented M8 · the owner's request on 2026-12-25

**Context.** The owner wants to test a player "to the max" without
playing there: XP, level and every research.

**Decision.** Two admin routes set XP and the research levels directly.
The level is not stored; it is read from the XP, so setting a level is
setting the XP at which it starts. Research levels are checked only
against what the config defines (the node exists, the level is not above
its highest). What a player would need first (the nodes it requires, the
HQ level, the Tech Center's level) is not checked, and a research under
way is ended, since finishing it would add a level to what was just set.

**Consequences.** An admin can put a player in a state no player could
reach, such as upgrades researched without a Tech Center; the rules read
those levels as they are. XP set lower leaves buildings above what the
level allows; they stay. Setting all of a form is three requests, each
its own transaction, so a failure part way leaves the earlier ones done.

## ADR-053 · A month of steady play, and heroes at 25 gems

**Status:** Implemented M8 · interim · the owner's choices on 2026-12-26

**Context.** No bot had played past the first hours. One that plays as a
steady player would (three sittings of twenty minutes a day, island and
marches, `tests/month.rs`) had everything at its highest level on day 27
to 29, but player level 20, HQ 10 and a unit at the cap came by day 10;
the rest was waiting for research. Gems and pearls arrived at about 38 a
day each while all four heroes together cost 12 gems. The owner chose a
month for the whole climb, stretched rather than left as it was, and
prices that follow the level.

**Decision.** Only the XP table changes for the pace: its first three
levels are as before and level 20 needs 50,000 XP (was 22,000). Building,
research and training prices, loot and fields are untouched. A hero costs
25 gems (was 3). A conversion to special forces already cost the unit's
level in gems and in pearls and stays so. `BALANCE` is 4. A steady player
is taken to be an hour a day, and the top to be player level 20, the HQ
and every building it allows at level 10, and every research node at its
highest level; unit levels are left out, since each doubles the price.

**Consequences.** Three runs: HQ 10 on day 18, 20 and 24, everything on
day 26, 28 and 36; much of the spread is how many pirate camps are in
sight. A player who already has XP keeps it, so their level can fall
under the new table; buildings above what the level allows stay. Left
open: every island camp is a safe win at every sitting from early on, and
pirates in sight run out, so the late game has little to fight; gems and
pearls still pile up (about 1,200 each at the end, against some 400 for a
whole force converted at level 14 and 100 for the heroes); a server
taking the new balance drops a config an admin edited (ADR-043).

## ADR-054 · Camps above level 10

**Status:** Implemented M8 · interim · the owner's choice on 2026-12-26

**Context.** The month bot (ADR-053) won every island camp at every
sitting from the first days: the strongest camp was six units of level 4,
met at player level 7, while the player goes on to units of level 14.
Pirates stopped at level 10. The owner chose stronger camps for the late
game.

**Decision.** Bandit camps get levels 11 to 20 and pirate camps 11 to 14,
in the default config only; the rules already place camps by the player's
level up to however many levels the config holds. Levels 1 to 10 are as
they were, so the first days are unchanged. From 11 a bandit force is one
unit level stronger for nearly every camp level, up to fourteen units of
level 12; pirates keep their pattern. Loot above level 10 does not follow
the force's training cost, which doubles a level: it rises by a fifth a
level from what level 10 pays. XP stays ten a camp level (forty for
pirates), so the late camps pay more of it, and the top of the XP table
is raised again to hold the month: level 20 at 58,000. `BALANCE` is 5.

**Consequences.** Three runs of the month bot: in the middle of the game
it wins about thirteen camps a day without a loss instead of all
eighteen; HQ 10 on day 19, 20 and 21; everything on day 26, 27 and 27, a
narrower spread than before. At the very top all six camps are safe
again: the last camp is fourteen units of level 12 against a force of
twenty-eight at 13 and 14. With fourteen pirate levels instead of ten,
fewer of the camps placed on the map are of the lowest levels. Pirates in
sight still run out; that is where they are placed, not how strong they
are, and is left as it was.

## ADR-055 · A pirate camp near every island

**Status:** Implemented M8 · interim · the owner's choice on 2026-12-26

**Context.** A beaten pirate camp is replaced on any free cell of the map,
so the camps a player can see are used up and what happens after that is
luck: the month bot beat between 64 and 135 camps in a month, and reached
everything between day 26 and day 30. Fields had the same fault and are
kept near each island (ADR-047). The owner chose the same for pirates.

**Decision.** Every `world.pirate_refresh_minutes` (60) the populator sees
that each island has `world.pirates_near_island` (1) camps within the
starting sight of 8 cells, and adds what is missing. It is timed, where
fields are not, because a camp back within the minute would be a fight
without end. A camp added this way is of a level up to
`1 + owner's level / 2`, drawn as on the rest of the map with low levels
the common ones; a camp stronger than that does not count as there, or
camps too strong to fight would hold the places for good. The owner's
level is read from the stored XP, inside the populator's transaction. Both
numbers default in for a stored config, so `BALANCE` stays 5. The total on
the map can now stand above `world.pirate_camps`, by at most one camp an
island.

**Rejected.** Three camps of the owner's best level, as first built: the
bot then won thirteen pirate fights a day, each paying the most XP and
loot it could, and held level 20 and HQ 10 on day 12. Two or three camps
of spread levels: HQ 10 on day 15 or 16.

**Consequences.** Six runs of the month bot with one camp: HQ 10 on day
15, 16, 17, 17, 17 and 19; everything on day 25, 25, 26, 26 and 27 (one
run stopped when the test machine ran out of sockets); 131 to 187 camps
beaten by day 24. Every player now plays at what was the lucky end:
HQ 10 comes about three days sooner than the 19 to 21 of ADR-054, and the
month holds. A new island waits up to an hour for its camp; chance gives
about three in sight meanwhile. A player who signs in every hour gets a
camp each time, twenty-four a day at most.

## ADR-056 · The XP table after pirates near home

**Status:** Implemented M8 · interim · the owner's choice on 2026-12-26

**Context.** With a pirate camp always in sight (ADR-055) the month bot
held HQ 10 on day 15 to 19, about three days sooner than the 19 to 21 the
table was set for (ADR-054). The owner chose to slow the climb.

**Decision.** The last five levels of the default XP table are raised:
levels 16 to 20 need 23,000, 31,000, 41,000, 54,000 and 70,000 XP (they
were 22,000 to 58,000). Levels 1 to 15 are as they were. `BALANCE` is 6,
so every server takes the new defaults at its next start.

**Consequences.** Four runs of the month bot: HQ 8 on day 8, 8, 8 and 9;
HQ 10 on day 20, 20, 21 and 23; everything on day 26, 26, 27 and 28. A
player between 22,000 and 70,000 XP can find their level one or two lower
than it was; nothing they have built is taken away.

## ADR-057 · Special weapons, paid in gems and pearls

**Status:** Implemented M8 · interim · the owner's choice on 2026-12-26

**Context.** The month bot ended with about 1,200 gems and 1,200 pearls and
nothing to buy. DESIGN §2 always named special weapons as a use for both,
but they were never built. Of three designs the owner chose this one, and
"modest" for how strong it may make a player.

**Decision.** Three upgrade nodes at the end of the default tech tree, one
for each branch: +4% attack a level, five levels, for 20 gems and 20 pearls
times the level plus gold, food and oil. They need the Special Forces node
and the branch's own, and follow the Tech Center's level like every
upgrade. A `TechNode` has a price in gems and in pearls, 0 for every other
node and for a stored one without them. `BALANCE` is 7, so every server
takes the new tree at its next start; what players have researched stays.

**Rejected.** Ten levels of 2%, as first built: one research runs at a
time, so thirty more levels put everything at its highest on day 33.
Buying hero XP, and finishing timers for gems: the owner's other options.

**Consequences.** All fifteen levels cost 900 gems and 900 pearls. Four
runs of the month bot, which buys them as soon as it can: under 120 of
either in hand up to day 18; HQ 10 on day 21, 22, 22 and 23; everything on
day 29, 30, 30 and 30, two or three days later than before. Once the last
level is bought they pile up again, to about 600 at the end. The bot does
not convert units, which costs a real player more. A raider at the top
hits harder: 1.7 times instead of 1.5 before heroes, which is 13% more.

## ADR-058 · An endless stronghold

**Status:** Implemented M8 · interim · the owner's choice on 2026-12-26

**Context.** At the very top every island camp is safe again (ADR-054): a
player fields 28 units of level 13 and 14 and the strongest camp is
fourteen of level 12. The owner chose a stronghold on every island that
grows a step with every defeat, paying gems and pearls, over a shared
world boss and over elite camps.

**Decision.** `bandits.stronghold` holds a force, a growth factor, a player
level and a payment. Each stage is the same force with its attack and hit
points multiplied by the growth once more, given to the fight as the
defender's bonus, so there is no list of stages to run out and a report
replays like any other. By default it opens at player level 20, holds ten
army, nine navy and nine air units of level 12, grows by a tenth a stage,
and pays 10 gems and 10 pearls once for each. It gives no XP, no other loot
and nothing to the hero. A fight is instant, like one with a camp; there is
no wait between tries, since the units lost are the price of one. Losses
are wounded or dead as against camps. The player's state keeps only the
number of stages beaten.

It has no tile. An island stored before this may have none free, so it is
opened from a strip on the rail. Both the settings and the counter default
in for what is already stored, so `BALANCE` stays 7.

**Consequences.** Two runs of the month bot, which attacks only when all of
32 previews win with at most seven units lost: everything on day 28 and 30,
as before. The stronghold opens on day 22; one to five stages fall at once,
ten or eleven by day 28, eleven or twelve a week or so after everything is
at its highest. The growth is compound: a unit level, 2.2 times as strong,
is worth about eight stages. Units of level 20 set where the ladder ends in
practice. A whole ladder of twelve stages pays 120 of each, so gems and
pearls still pile up at the top.

## ADR-059 · Art drawn by a script, one sheet in the program

**Status:** Implemented M8 · the owner's choice of style on 2026-12-27

**Context.** Units, buildings and the maps were coloured squares with a
number. Nobody on the project draws. Of three samples of the same corner of
an island the owner chose small solid models over round tokens and pixel
art, and a few looks for each branch over one, or one for every level.

**Decision.** `scripts/draw-art.py` draws every picture from boxes, faces
and lines in the island's own coordinates and writes `assets/atlas.png`,
which is committed and built into the client. A look covers several levels
and is chosen by level in `art.rs`, to fit the default names: that makes six
or seven looks a branch, since a submarine or a carrier appears more than
once on the way up. An admin who renames units does not change their looks.
The number on a plate still tells the exact level, and is drawn above every
picture.

**Consequences.** The sheet is about 300 KB. Changing a picture means
running the script (Python with Pillow) and committing the result; adding
one means a line in both lists, and a test fails when their lengths differ.
An artist's pictures can replace the sheet cell by cell. There are no
animations and every unit faces one way, also on a march. (Both changed by
ADR-060.)

## ADR-060 · Movement by showing three sheets in turn

**Status:** Implemented M8 · interim · the owner chose "Bring the art to life"
on 2026-12-27; the way it is done is mine

**Context.** Every unit looked to the lower right and nothing moved
(ADR-059). A sheet with every direction and every step would be larger than
the 2048 pixels each way that every browser can show.

**Decision.** The script draws three sheets with the same layout, one for
each step of a movement. A picture is moved by taking it from the next
sheet: every 0.07 seconds for the three aircraft with rotors, every 0.35 for
all else. Units are drawn from the front and from behind; the script draws the
back view from the same shapes, with the nearer one covering the farther.
Mirroring them gives the four directions of the grid. A unit turns while it
is dragged, walks to a camp and back, or marches on the world map, and looks
to the front again at rest: nothing about it is stored. What is wounded,
away, in training or beaten stands still.

A flash marks a unit that gained a level by merging, and smoke a bandit camp
that fell. The client finds both by comparing the state it had with the one
the server sent, so they show what happened and not what was asked for.

**Consequences.** The three sheets are about 1.3 MB in the program instead of
0.3. On a mirrored picture the light comes from the other side. A new picture
that moves needs no code. Pirates beaten on the world map do not smoke
(they do since CR-0036, found by comparing two views), and another player's
march is still a "?": what it is made of is not known.

---

## ADR-061 · A new island lies near another one

**Status:** Implemented M8 · interim · mine, found while preparing the week of
play; replaces ADR-023

**Context.** Islands were placed anywhere on a 256×256 map. In a simulation
with five players the nearest neighbour is 67 cells away in the median case,
and a view reaches 8 cells at first and 4 more for each level of the
Communication Center. A small group would hardly ever have met, and raids are
half of the game.

**Decision.** A new island goes on a random free cell within
`world.neighbour_within` cells (16) of an existing island picked at random,
still at least `island_spacing` from all. When 200 tries find no room, or when
the number is 0, it goes anywhere as before. 16 is what a Communication Center
of level 2 sees.

**Consequences.** Islands grow in clusters. Existing islands stay where they
are, and one that nobody plays attracts new ones like any other. In the guest
sandbox the computer players and the guests live near each other too, so a
guest is likelier to be raided once after five minutes; the shield after a
defeat turns the others back. Strong players are neighbours of new ones, who
have their 48 hours of peace.
