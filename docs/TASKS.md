# Neo War — work ledger

Every unit of work has an **id**, lives under exactly one **task version**,
and carries its own **checklist**.

Companion files, and what each is for:

| File | Holds |
|---|---|
| **TASKS.md** (this file) | what is to be done, by id and task version, with its checklist |
| [CHANGELOG.md](CHANGELOG.md) | what was done, one line per change |
| [CHECKLIST.md](CHECKLIST.md) | how far the roadmap milestones have got |
| [DECISIONS.md](DECISIONS.md) | why things are the way they are |
| [PLAN.md](PLAN.md) | how M0–M5 were built, before this ledger existed |

Milestones M0–M5 were finished before this file was started (2026-12-23) and
are not back-filed as items: their tasks, checks and decisions are in
`PLAN.md`, and their state is in `CHECKLIST.md`. Ids start with M6.

---

## Format

### Ids

`FEAT-0001` · `BUG-0001` · `CR-0001` — four digits, allocated once, **never
reused and never renumbered**, because commits and changelog lines point at
them.

| Prefix | Means |
|---|---|
| `FEAT` | new capability a player, an admin or an operator can see |
| `BUG` | behaviour that contradicts the design, or a crash |
| `CR` | change request: a deliberate change to existing behaviour that is neither new capability nor a defect |

The next free number per prefix:

```bash
grep -oE '^### (FEAT|BUG|CR)-[0-9]{4}' docs/TASKS.md | sort | tail -5
```

### Task version headings

```
  ## v0.0.1 — Planned
```

(Indented here only so this example is not itself matched as a heading.)

- A task version is **the owner's batch label**: a bag of work to be done
  together. It is not the game's release number and nothing here moves the
  version in `Cargo.toml`.
- Status is `Planned`, `In-Progress`, or `Done <YYYY-MM-DD>` — "done" meaning
  every item in the batch is `Completed`.
- Unscheduled work sits under `## Backlog`. An item belongs to exactly one
  heading; moving it means moving the whole `###` block.

### An item

```markdown
  ### FEAT-0004 · Marches and the march loop
  - **State:** Pending · **Spec:** docs/DESIGN.md §10, docs/ARCHITECTURE.md §5 · **Milestone:** M6
  - **Depends on:** FEAT-0001
  - [ ] <step>
  - [ ] <step>
  - [ ] Test: <what it asserts>
  - [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
  - [ ] App: browser client on a throwaway database — <what to click or look at>
  - [ ] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
  - **Notes:** <anything that would otherwise be lost>
```

Rules that keep the file honest:

- **State** is `Pending`, `In-Progress`, `Completed` or `Blocked`. `Completed`
  only once every box is ticked, with one exception: when the owner closes an
  item with boxes still open, the boxes **stay open** and **Notes** says so
  and what went unchecked.
- The last four boxes (**Test**, **Gate**, **App**, **Docs**) are on every
  item. A box is ticked only when that check actually ran and passed. A check
  that was not made stays unticked with the reason in **Notes** — never ticked
  optimistically. An item with no screen says `App: none — server only` and
  that box is ticked with the Test box.
- `Blocked` always has a reason in **Notes**.
- **Depends on** names ids. A batch runs dependencies first.
- A `BUG` gets a reproducing test before the fix.
- A decision made while working an item gets a record in `DECISIONS.md`, and
  the item's **Notes** names it.

### Commits

Reference the id in the footer so history maps back to the ledger:

```
Add marches and the march loop

Refs: FEAT-0004
```

### Latest Vacant/Free Task

```
Version : v0.0.3
Features : FEAT-0015
Bugs : BUG-0004
Change Request : CR-0003
```

---

## v0.0.1 — Done 2026-12-23

Milestone M6 — World map and PvE
([ROADMAP.md](ROADMAP.md#m6--world-map-and-pve)).

> **Exit:** a march sent before a server restart still arrives on time after
> it; a client never receives an object outside its visible area.

The split below follows the roadmap's bullets and `PLAN.md`'s outline row. The
steps are a first cut: `/milestone M6 start` refines them against
`docs/DESIGN.md` §10 and `docs/ARCHITECTURE.md` §5, §6 and §9 before any code
is written.

### FEAT-0001 · World tables, generation and island placement
- **State:** Completed · **Spec:** docs/DESIGN.md §10 (Layout), docs/ARCHITECTURE.md §4, §9 · **Milestone:** M6
- [x] Config: world size and placement settings, validated
- [x] Migration: `world_objects`; position on `players` (the shield column is left to M7, which is the first to read it)
- [x] A new player's island is placed on a free spot of the 256×256 map; existing players are placed at first load
- [x] Test: islands never overlap; placement is the same for the same seed; a full region is refused cleanly
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — server only
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. Placement is uniformly random over the whole map (ADR-023, interim): with 256×256 cells and a view of 8, two players will rarely see each other — for M7 and M8 to look at.

### FEAT-0002 · Populator: pirate camps and resource fields
- **State:** Completed · **Spec:** docs/DESIGN.md §10 · **Milestone:** M6
- **Depends on:** FEAT-0001
- [x] Config: how many pirate camps and resource fields of each kind the map holds, and their levels and amounts
- [x] The populator keeps the world stocked as objects are beaten or emptied
- [x] Test: a map short of camps and fields is restocked to its configured counts and not beyond
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — server only
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. There is no respawn delay: a beaten camp or an emptied field is replaced somewhere else at the next pass, at most a minute later. The test runs the pass by hand. The timer was seen working on a real server with a throwaway database (2026-12-23): a new map held 1000 camps and 1160 fields a few seconds after the start. First-guess numbers for M8: 1000 camps and 1160 fields on 65,536 cells, about seven objects in a new player's view; low pirate levels are the common ones.

### FEAT-0003 · Visibility and server-side fog
- **State:** Completed · **Spec:** docs/DESIGN.md §10 (Fog of war), docs/ARCHITECTURE.md §9 · **Milestone:** M6
- **Depends on:** FEAT-0001
- [x] A view radius from the Communication Center's level, in config (gives the building its effect, ADR-017)
- [x] A world route that returns only objects inside the caller's visible area
- [x] Test: **the exit check** — for many random worlds and positions, nothing outside the radius is ever returned, by any route or push
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — server only
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. The exit check passes for the route (`a_player_is_never_sent_anything_outside_their_sight`: four players on a fully stocked map, and a march followed cell by cell; the view must equal exactly what lies inside the sight) and for the push (`an_event_reaches_the_players_who_can_see_it_and_nobody_else`; an event carries no data, ADR-025). A march order on a target in the fog is refused exactly like one on an empty cell. Another player's march is sent only as the point where it is (ADR-021).

### FEAT-0004 · Marches and the march loop
- **State:** Completed · **Spec:** docs/DESIGN.md §10 (Marches), docs/ARCHITECTURE.md §5 · **Milestone:** M6
- **Depends on:** FEAT-0001
- [x] Migration: `marches`; march states as in ARCHITECTURE §5
- [x] Commands to send and recall a march; units on a march cannot be merged, moved or picked again
- [x] The march loop picks up due marches with `SKIP LOCKED` and resolves them (ADR-020)
- [x] Test: **the exit check** — a march sent before a server restart arrives on time after it; two loops running at once resolve each march once
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — server only
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. Exit check: `a_march_sent_before_a_restart_arrives_on_time_after_it` (300 seconds out: nothing at 299, the fight at 300, home at 600, across a restart and a new login), with `a_server_that_was_down_…` and `two_loops_running_at_once_…`. March slots by HQ level are checked here already (the third step of FEAT-0008). Known and left: a march whose resolution fails every time (an unreadable island, say) is retried first on every pass and holds up the marches due after it; a panic costs one pass, not the loop. With several loops, two marches reaching the same node in the same second may be served out of order. The tests run a pass by hand. The one-second timer was seen working on a real server with a throwaway database (2026-12-23), driven over HTTP: ten units sent to a camp one cell away arrived after 60 seconds, won, and were home with 178 gold after another 60.

### FEAT-0005 · Pirate camps, gathering and recall
- **State:** Completed · **Spec:** docs/DESIGN.md §10 (Marches), §6 · **Milestone:** M6
- **Depends on:** FEAT-0002, FEAT-0004
- [x] A march that reaches a pirate camp fights it and carries the loot home; survivors and wounded as in island fights
- [x] A march that reaches a resource field gathers until full or recalled, then returns
- [x] Battle reports for world fights, replayable like island ones
- [x] Test: loot arrives only when the march is home; a recalled gatherer brings what it had; a lost fight returns the wounded
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — server only
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. XP is given at the fight, loot when the march is home (ADR-022). First-guess numbers for M8: army 60, navy 90, air 180 cells an hour; a unit carries 200 per level; gold and food fields give 3600 an hour; 70% of losses to pirates are wounded. A level 1 pirate camp (3 navy and 2 army units) against ten level 1 army units was not measured.

### FEAT-0006 · WebSocket push
- **State:** Completed · **Spec:** docs/ARCHITECTURE.md §6 (WebSocket) · **Milestone:** M6
- **Depends on:** FEAT-0003, FEAT-0004
- [x] A WebSocket hub, authenticated with the session token; one connection per session
- [x] Events for march progress, world changes in view, and `ConfigChanged`
- [x] `neowar-net`: a WebSocket client for desktop and browser
- [x] Test: an event reaches the players who can see it and nobody else; a replaced session's socket is closed
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — seen through FEAT-0007
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. Four events, none with data (ADR-025). Tests: `an_event_reaches_the_players_who_can_see_it_and_nobody_else` and `a_push_connection_ends_with_its_session_and_needs_one_to_start` (a bad token, a replaced session, a logout, a disabled account). The desktop client cannot open `wss://` until `ewebsock`'s `tls` feature is on: for FEAT-0010.

### FEAT-0007 · Game client: the world view
- **State:** Completed · **Spec:** docs/DESIGN.md §10, docs/ARCHITECTURE.md §10 · **Milestone:** M6
- **Depends on:** FEAT-0003, FEAT-0005, FEAT-0006
- [x] A world screen beside the island: fog, your island, pirate camps, resource fields, marches moving
- [x] Send a march from a force picker; recall it; a list of marches with countdowns
- [x] Test: projection and picking for the world view, as for the island
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: browser client on a throwaway database — open the world, march on a pirate camp, read the report, gather, recall
- [x] Docs: DESIGN/ARCHITECTURE · README screenshot · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. Tried in the browser on a throwaway database with a prepared island (an HQ of level 3, eight units of level 3, two heroes; a level 1 camp and a gold field put one cell away): the map showed the island, seven objects and the edge of the fog; twelve units marched on the camp and four on the field, each march with its own sight circle and countdown; the units showed grey on the island; the report opened by itself when the fight was over (the push); the gatherer was recalled after about twenty seconds with 21 gold; both came home and the resources read 191 gold, 155 food, 71 oil, 1 tech crate. **Not tried by hand:** the desktop build of the world screen; another player's island or march on the map (one player only); a lost fight; a full gathering; the reconnect after a dropped connection; the report's "Pirates" label, reworded after the check. The corner window still shows the island's hints while the map is open. Balance, for M8: a starting island of sixteen level 1 army units loses to a level 1 pirate camp only narrowly or not at all depending on merges — not measured; the gold field one cell away fills a 1200 carry in twenty minutes.

### FEAT-0008 · Heroes on marches, march speed research and march slots
- **State:** Completed · **Spec:** docs/DESIGN.md §4 (HQ defaults), §5, §9 · **Milestone:** M6
- **Depends on:** FEAT-0004
- [x] A march may take one hero who is not already away; the leader of M5 keeps leading island attacks unless out on a march (ADR-016; the owner was offered three options on 2026-12-23 and did not pick, so the recommended one stands)
- [x] The march-speed tech node the design lists (ADR-017)
- [x] The HQ level limits how many marches are out at once (built with FEAT-0004)
- [x] Test: a hero cannot be on two marches; a state saved with a `leader` still loads
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: browser client on a throwaway database — send two marches with different heroes
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23 (ADR-026). In the browser: one march led by the Sergeant and one by the Quartermaster were out together, and the second march's list no longer offered the Sergeant. The hero's XP and the speed bonus were not looked at by hand; the rule tests cover them. A hero away on a march still gives the training bonus. Also for the owner: any account that opens the game gets an island, an admin included.

---

## v0.0.2 — Done 2026-12-23

Milestone M7 — PvP ([ROADMAP.md](ROADMAP.md#m7--pvp)).

> **Exit:** two bot players raid each other through a full cycle; every
> shield rule has a test.

### FEAT-0011 · Raid and shield rules
- **State:** Completed · **Spec:** docs/DESIGN.md §10 (PvP), §6 · **Milestone:** M7
- [x] A `pvp` config section: loot share, wounded shares for both sides, peace and post-defeat shield hours; validated
- [x] `shield_until` and `unread_raids` in the island's state; a new island starts under the peace shield
- [x] `fight_raid`: every idle unit defends with the island's leader; loot is a share of gold, food and oil within what the survivors carry; the loser of a defence gets a shield
- [x] `start_raid`: ordering a raid ends the raider's own shield
- [x] Test: a winning raid, a failed one, the carry limit, a shielded island, the shield ending on aggression, who defends, an empty island, the leader's bonus, an island stored before raids
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — rules only
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. Ten rule tests in `neowar-shared` (`rules::tests`, from `raid_loot_is_a_share_of_the_basics_within_the_carry` on) and `the_pvp_section_is_validated`. What the design left open is decided in ADR-027, interim; the owner has not been asked. Two older server tests expected a new island without a shield and now expect the peace shield.


### FEAT-0012 · Raid marches on the server
- **State:** Completed · **Spec:** docs/DESIGN.md §10 (PvP), docs/ARCHITECTURE.md §3, §5 · **Milestone:** M7
- **Depends on:** FEAT-0011
- [x] A march order with the mission `raid` on another player's island in sight; refused on a shielded island, on one's own, and in the fog
- [x] On arrival both players' rows are locked in ascending id order; the fight, the loot and the shield are one transaction
- [x] A raid that arrives at an island shielded meanwhile turns home without a fight
- [x] The world view shows whether an island is shielded
- [x] Test: **the exit check** — two bots raid each other through a full cycle
- [x] Test: two raids arriving on one island at the same moment stay consistent (one fight, one shield, no resource created or lost)
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — seen through FEAT-0014
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. Exit check: `two_bots_raid_each_other_through_a_full_cycle` — two raids in 56 simulated hours; the first took 2000 gold, 1000 food and 200 oil, the second took 400, 200 and 40 back; sixteen defenders fell each time; the totals of gold, food and oil are the same at the end as at the start. Each of the six shield rules is asserted on the way, and in the rule tests. The bots are given an HQ and stronger units in stored state, then use only game commands (ADR-027). `two_raids_arriving_together_fight_once_and_lose_nothing` runs two march passes at once with the defender's id between the raiders': one fight, one shield, nothing created or lost; run five times in a row. `a_raid_needs_another_players_unshielded_island_in_sight` covers the refusals and a lost raid. Known and left: an admin cannot yet see or lift a shield; a disabled account's island can still be raided. Balance, for M8: a lost defence costs every idle unit, and with the default hospital only some of the 70% can be wounded.


### FEAT-0013 · Reports for both sides and offline defence
- **State:** Completed · **Spec:** docs/DESIGN.md §10 (PvP) · **Milestone:** M7
- **Depends on:** FEAT-0012
- [x] A raid's report is stored for the attacker and the defender, and each reads it from their own side
- [x] The defender is told at once when connected, and at the next login when not
- [x] Test: a player raided while logged out finds the report and the losses at the next login
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — seen through FEAT-0014
- [x] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. `a_player_raided_while_logged_out_finds_the_report_at_the_next_login`; a third player sees neither report. The connected defender is told by the push: seen in the browser.


### FEAT-0014 · Game client: raids, shields and reports
- **State:** Completed · **Spec:** docs/DESIGN.md §10 (PvP) · **Milestone:** M7
- **Depends on:** FEAT-0012, FEAT-0013
- [x] Click another player's island on the map to raid it; a shielded island says so and cannot be picked
- [x] The player's own shield and its countdown; a warning that raiding ends it
- [x] A list of reports, each from the reader's side; a notice of raids suffered while away
- [x] Test: none beyond the shared rules the panels preview with — say so
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: browser client on a throwaway database, two players — raid, read both reports, see the shield, raid back
- [x] Docs: DESIGN/ARCHITECTURE · README screenshot · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Done 2026-12-23. No client test: the panels preview with the shared rules, which are tested. Tried in the browser on a throwaway database with two players, the rival driven through the API: the rival's island showed cold blue with "shielded for 47 h 53 min" and could not be picked; when the rival raided, his island lost the colour, his march showed as a point, and the report opened by itself from the defender's side (8 units lost, 1000 gold, 400 food and 100 oil taken, an 8-hour shield in the corner window); units out gathering did not defend; the raid panel warned that raiding ends the shield; the raid back won, took 1200 gold, 480 food and 120 oil, ended my shield and left the rival shielded; the reports list showed both and opening it cleared the notice. **Not tried by hand:** the desktop build; the notice at a fresh login after being raided while signed out (the server test covers the state); a lost raid and a held defence on screen; two wordings changed after the check (the raid notice, and "0 XP" dropped from a raid's gains).


---

## Backlog

Not scheduled. M7 and M8 are filed as items when they are next; only work
that would otherwise be forgotten is listed here.

### BUG-0001 · A tap on a menu button is also taken as a click on the island
- **State:** Pending · **Milestone:** M8
- [ ] Ignore island clicks in a frame where egui used the pointer
- [ ] Test: a reproducing test of the input system, if it can be driven without a window; otherwise say so
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: browser client with touch emulation — pick a building from the build menu; the placement stays armed
- [ ] Docs: CHANGELOG · GOTCHAS
- **Notes:** Found in M4. A mouse does not trigger it; a touch tap or automation does. See `docs/GOTCHAS.md` → Game client.

### BUG-0002 · Grid lines are drawn over building sprites
- **State:** Pending · **Milestone:** M8
- [ ] Draw buildings above the grid
- [ ] Test: none possible without a window — say so
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: browser client — a building shows no lines across it
- [ ] Docs: CHANGELOG · GOTCHAS
- **Notes:** Found in M4. Cosmetic; may disappear with real art.

### BUG-0003 · The M5 exit bot passed or failed by luck
- **State:** Completed · **Milestone:** M5 · **Source:** the first GitHub CI run to reach the tests, 2026-12-23
- [x] The bot goes on until a unit of every branch is on the island, instead of asserting it after stopping
- [x] The bot trains a unit of any branch it has none of before spending on research, buildings and upgrades
- [x] Test: the bot test itself, run 20 times in a row — 20 passed, 3.2 to 11.7 simulated hours
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — a test only
- [x] Docs: CHECKLIST · README · GOTCHAS
- **Notes:** Two faults in the test, none in the game. It stopped as soon as every building and node was done and then asserted a unit of every branch was on the island; when a navy or air building finished last, none was yet. With that fixed, about one run in three never finished: the bot spent every coin on research, upgrades and army training, and never had gold left for a first navy or air unit. Before both fixes, 6 of 19 local runs failed. The M4 bot test may share the pattern of asserting on a random outcome; not examined.

### CR-0001 · The login limit behind a reverse proxy
- **State:** Pending · **Milestone:** M8
- [ ] Take the client address from a trusted forwarding header when configured, and only then
- [ ] Test: with the setting off, a forged header changes nothing
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: none — server only
- [ ] Docs: ARCHITECTURE · CHANGELOG · DECISIONS
- **Notes:** From M1: the limit is per address and held in memory; behind a proxy every player shares the proxy's address.

### CR-0002 · Migrate islands instead of replacing them
- **State:** Pending · **Milestone:** M8
- [ ] An island with an older `schema_version` is migrated forward, never replaced
- [ ] Test: an island saved by each earlier schema loads with its units, buildings and resources intact
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: none — server only
- [ ] Docs: ARCHITECTURE · CHANGELOG · DECISIONS (supersedes ADR-018)
- **Notes:** Must be done before real players exist.

### FEAT-0009 · Guest sandbox
- **State:** Pending · **Spec:** docs/ROADMAP.md → After version 1
- [ ] Settle the open points first: a private sandbox per guest or a shared one; how NPC players behave; a limit on concurrent guests
- [ ] A guest plays without an admin-made account, for exactly 15 minutes, then the game restarts and progress is lost
- [ ] Guests play in a world with NPC players only; nothing they do touches the real world
- [ ] Test: a guest session ends at 15 minutes; no guest command can read or change real-world data
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: browser client — play as a guest until the restart
- [ ] Docs: DESIGN/ARCHITECTURE · README · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** Requested by the owner on 2026-12-22. After version 1; needs the world map and NPC opponents (M6 at the earliest).

### FEAT-0010 · Deployment: Docker Compose, a remote and a first CI run
- **State:** In-Progress · **Milestone:** M8
- [ ] A new `infra/` folder with a Docker Compose file, `.env` (git-ignored) and `.env.example` (task 0.2, moved from M0). The compose file pulls the server image from the owner's Forgejo registry (`git.zacx.net`, running in OrbStack on the owner's Mac mini)
- [ ] Move `db/.env` into `infra/` and remove the `db/` folder; update everything that names `db/.env` (the server's settings, the test harness, `.gitignore`, the rules, README, GOTCHAS)
- [ ] Build and publish the server image to the Forgejo registry (a Dockerfile, and who builds it — to settle when this is planned)
- [x] A git remote: `origin` on Forgejo, with GitHub as a second push URL (the owner, 2026-12-23)
- [x] `.github/workflows/ci.yml` green on GitHub for a pushed commit (task 0.7) — `b56ff38`, 2026-12-23: fmt, clippy and 126 tests
- [x] A `.forgejo/workflows/ci.yml` that suits the Forgejo runner: manual checkout, PowerShell, no containers, the whole gate including the wasm clippy step
- [x] The owner sets the Forgejo repository secrets `NEOWAR_CI_PG_USER` and `NEOWAR_CI_PG_PASSWORD` (a PostgreSQL account on the runner with CREATEDB) — done 2026-12-23; run 5 passed the settings check
- [x] The Forgejo workflow green for a pushed commit — run 6 on `b740a24`, 2026-12-23: the whole gate, 126 tests
- [ ] Add the wasm clippy step to the GitHub workflow too, so both run the whole gate
- [ ] Test: `docker compose up` gives a server that answers the health check
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: the browser client served by the composed server
- [ ] Docs: README · ARCHITECTURE §12 · CHANGELOG · CHECKLIST
- **Notes:** The `infra/` layout and the Forgejo registry were asked for by the owner on 2026-12-23, to be done later (after M6 was started). For the compose layout (its own network and so on), follow the owner's other Forgejo projects that use Docker Compose. Docker is not installed on the development machine. The first CI run (2026-12-23, `bc66728`) failed on both forges. GitHub: `libudev-sys` could not find `libudev`; the workflow now installs Bevy's Linux packages, and that fix has not run yet. Forgejo: failed in 27 s and its log was not read; the sibling project's runner is a Windows machine without Node, published actions or containers, so the GitHub workflow (`ubuntu-latest`, `actions/checkout`, a PostgreSQL service) is unlikely to work there. Its own workflow (written 2026-12-23, not run yet) follows zenith-desklet's and assumes the same runner; the tests use the runner's PostgreSQL through two repository secrets. It builds into `C:\nw-ci`, which a Bevy debug build will fill with several gigabytes.
