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
Version : v0.0.4
Features : FEAT-0035
Bugs : BUG-0019
Change Request : CR-0035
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

## v0.0.3 — In-Progress

M8, hardening and release. The milestone's exit is the owner's to run: a
small group plays for a week without data loss or a blocking bug.

### CR-0002 · Migrate islands instead of replacing them
- **State:** Completed · **Milestone:** M8
- [x] An island with an older `schema_version` is migrated forward, never replaced
- [x] Test: an island saved by each earlier schema loads with its units, buildings and resources intact
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — server only
- [x] Docs: ARCHITECTURE · CHANGELOG · DECISIONS (supersedes ADR-018)
- **Notes:** Done 2026-12-23. `PlayerState::from_stored` in `neowar-shared` (ADR-028). Only one earlier schema exists: 1, from M2, with the grid and its units only. Tests: `an_island_of_schema_1_is_brought_forward_with_every_unit`, `an_island_of_schema_2_from_before_buildings_loads_unchanged` (the fields added since M3 are defaults), `an_island_that_cannot_be_read_is_an_error_not_a_new_island`, and on the server `an_island_from_an_older_build_is_kept_and_brought_forward`, which replaces the test that expected a new island. A schema-1 island had no buildings or resources to keep; a unit standing where a bandit camp now is goes to the reserve.

### CR-0001 · The login limit behind a reverse proxy
- **State:** Completed · **Milestone:** M8
- [x] Take the client address from a trusted forwarding header when configured, and only then
- [x] Test: with the setting off, a forged header changes nothing
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — server only
- [x] Docs: ARCHITECTURE · CHANGELOG · DECISIONS
- **Notes:** Done 2026-12-23. `NEOWAR_TRUSTED_PROXY` holds the proxy's address; only a connection from it has its `X-Forwarded-For` believed, and only the last entry, the one the proxy wrote (ADR-029). Tests: four on the rule in `rate_limit`, and `a_forged_forwarding_header_does_not_get_around_the_address_limit` and `behind_a_trusted_proxy_the_limit_is_per_forwarded_address` on the server. Not tried behind a real proxy: there is none yet (FEAT-0010); the proxy must append to the header, as nginx, Caddy and Traefik do. From M1: the limit is per address and held in memory; behind a proxy every player shares the proxy's address.

### FEAT-0010 · Deployment: Docker Compose, a remote and a first CI run
- **State:** Completed · **Milestone:** M8
- [x] A new `infra/` folder with a Docker Compose file, `.env` (git-ignored) and `.env.example` (task 0.2, moved from M0). The compose file pulls the server image from the owner's Forgejo registry (`git.zacx.net`, running in OrbStack on the owner's Mac mini)
- [x] Move `db/.env` into `infra/` and remove the `db/` folder; update everything that names `db/.env` (the server's settings, the test harness, `.gitignore`, the rules, README, GOTCHAS)
- [x] Build and publish the server image to the Forgejo registry — written 2026-12-23 (a root `Dockerfile`; `docker` and `deploy` jobs in the Forgejo workflow). Built on Forgejo run 11 (`1b79c86`, 2026-12-23): 255 MB, 57.7 MB compressed, in 3m51s; published and deployed on run 13 (`02d52eb`), where `nw-server` came up healthy
- [x] The owner adds the secrets `REGISTRY_USER`, `REGISTRY_PASSWORD` and `DOTENV_PRODUCTION`, and a site entry for `nw-server:8080` in the shared Caddyfile that passes `CF-Connecting-IP` as `X-Forwarded-For`
- [x] A git remote: `origin` on Forgejo, with GitHub as a second push URL (the owner, 2026-12-23)
- [x] `.github/workflows/ci.yml` green on GitHub for a pushed commit (task 0.7) — `b56ff38`, 2026-12-23: fmt, clippy and 126 tests
- [x] A `.forgejo/workflows/ci.yml` that suits the Forgejo runner: manual checkout, PowerShell, no containers, the whole gate including the wasm clippy step
- [x] The owner sets the Forgejo repository secrets `NEOWAR_CI_PG_USER` and `NEOWAR_CI_PG_PASSWORD` (a PostgreSQL account on the runner with CREATEDB) — done 2026-12-23; run 5 passed the settings check
- [x] The Forgejo workflow green for a pushed commit — run 6 on `b740a24`, 2026-12-23: the whole gate, 126 tests
- [x] Add the wasm clippy step to the GitHub workflow too, so both run the whole gate — green on `344a108`, 2026-12-23
- [x] Test: `docker compose up` gives a server that answers the health check — the deploy job on run 13, and `https://neowar.zacx.net/api/health` answered with `database: true`, 2026-12-23
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 188 tests on Forgejo run 14 and on GitHub
- [x] App: the browser client served by the composed server — the owner signed in on `neowar.zacx.net`, 2026-12-23
- [x] Docs: README · ARCHITECTURE §12 · CHANGELOG · CHECKLIST
- **Notes:** 2026-12-23: the layout follows my-keep-pad, homepage, my-election and my-money-flow, read on the owner's Forgejo: a project name, `nw-` container names, `env_file: .env`, memory limits, health checks, the external `docker_app_net` for the proxy and an own `nw_data` network, named volumes, a `backup` profile, and CI that tags the image with the commit and `latest`, skips when the secrets are absent, and restarts only the server. Not copied: a development compose file (development here uses a local PostgreSQL), and my-money-flow's push to Forgejo's container address. Open risks, none tested: the image has not been built, so the Dockerfile may fail; the first build compiles the server and the browser client and may take half an hour on the runner; the layer holding the browser client is about 62 MB, under Cloudflare's 100 MB limit; the two new jobs need a runner with the label `ubuntu-latest` that this repository may use, and if there is none the run waits instead of failing. Earlier notes: The `infra/` layout and the Forgejo registry were asked for by the owner on 2026-12-23, to be done later (after M6 was started). For the compose layout (its own network and so on), follow the owner's other Forgejo projects that use Docker Compose. Docker is not installed on the development machine. The first CI run (2026-12-23, `bc66728`) failed on both forges. GitHub: `libudev-sys` could not find `libudev`; the workflow now installs Bevy's Linux packages, and that fix has not run yet. Forgejo: failed in 27 s and its log was not read; the sibling project's runner is a Windows machine without Node, published actions or containers, so the GitHub workflow (`ubuntu-latest`, `actions/checkout`, a PostgreSQL service) is unlikely to work there. Its own workflow (written 2026-12-23, not run yet) follows zenith-desklet's and assumes the same runner; the tests use the runner's PostgreSQL through two repository secrets. It builds into `C:\nw-ci`, which a Bevy debug build will fill with several gigabytes.

### FEAT-0015 · Backup and restore drill
- **State:** Completed · **Spec:** docs/ARCHITECTURE.md §12 · **Milestone:** M8
- **Depends on:** FEAT-0010
- [x] A way to back up the database and to restore it into an empty one, in the form the deployment uses — `infra/scripts/backup.sh` and `restore.sh`, both run in `nw-backup`
- [x] Test: a game is backed up, restored into a clean server, and played on (the key check of `docs/PLAN.md` for M8) — `a_game_backed_up_and_restored_into_a_clean_server_is_played_on`, 2026-12-24
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 243 tests, 2026-12-27
- [x] App: the drill run once against the composed server — 2026-12-27, in Notes
- [x] Docs: README · ARCHITECTURE §12 · CHANGELOG · CHECKLIST
- **Notes:** The test runs `pg_dump` and `psql`, the commands the scripts use, but not the scripts themselves: those need the container. The GitHub workflow installs the version 18 tools for the test. The drill, 2026-12-27, in Docker under WSL on the development machine: the production compose file with its `backup` profile, only the network names, a port and the server image changed (the registry's needs a sign-in, so it was built from the committed source). A game was made and backed up; the database's container and volume were removed; the dump was restored into the new empty one, and a dump of the data before and after was the same. The accounts signed in and a merge was accepted. `replace` put the same data back over a game that had gone on; a restore over a game without that word, of a missing file and of an incomplete dump were refused with nothing changed; cron wrote a dump by itself. It turned up BUG-0020 and CR-0035. **Not checked:** the live server on the Mac: whether its `backup` profile is running, and its own dumps.

### BUG-0023 · The admin client hid its Create button and its refusals
- **State:** Completed · **Severity:** major · **Milestone:** M8 · **Source:** trying the admin client by hand, 2026-12-28
- [x] Reproduce: at the size the window opens with, the New account row ran off the right edge, Create with it; with a long config the reason of a refused save was below the bottom edge
- [x] Fix: the row wraps; the message and the spinner stand beside the title, above the page; a message goes when the tab changes
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 247 tests, 2026-12-28
- [x] App: the admin client on a throwaway server, 2026-12-28: Create in sight and refusing an empty password, a refused long config, a server that is not there, a change of tab
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** No test: the admin client has none, and this is where things are drawn. **Not tried by hand:** an account made with a password from this window, a password reset sent from it, and the Grant button; the developer's tools may not fill in password fields nor drag a number.

### FEAT-0036 · The pages for the week of play
- **State:** Completed · **Milestone:** M8
- [x] A page for the players: signing in, the first steps, the other players, what to do when something goes wrong
- [x] A page for the owner: before the first day, each day, if it goes wrong, and when M8 is met
- [x] App: the first steps followed as a new player in the browser on a throwaway server, 2026-12-28
- [x] Docs: README · CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-28 chose "Prepare the play week". Followed by hand: signing in, the forced password change, merging, bandit camps of level 1 and 2, the HQ, the Research window and the world map. That corrected the page: after the HQ comes the Mint, and a Barracks needs the Army research first. **Not tried by hand:** the owner's page. Its `docker` commands run on the Mac, and the guest check needs two networks. The Server tab of the admin client was seen the same day (BUG-0023). The week itself is the owner's to run.

### CR-0037 · New islands lie near existing ones
- **State:** Completed · **Milestone:** M8 · **Decision:** ADR-061
- [x] Config: `world.neighbour_within`, 16 cells, 0 = anywhere; validated, and defaulted in a config stored before
- [x] Rule: a new island goes beside an existing one, and anywhere when there is no room
- [x] Test: 50 worlds of 20 islands, 0 = anywhere, and a crowded map; on the server, five new players
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 247 tests, 2026-12-28
- [x] App: in the browser on a throwaway server, 2026-12-28: five new players 12 to 14 cells from their nearest neighbour, and two of them seen from a Communication Center of level 2
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS (supersedes ADR-023)
- **Notes:** With five players the nearest neighbour used to be 67 cells away in the median case (simulated). Islands that exist are not moved. The world and raid tests, and the test of a computer player raiding a guest, count on nobody else being near, so they now set the number to 0; what they assert is unchanged.

### CR-0036 · Smoke where it is seen, and for pirates too
- **State:** Completed · **Milestone:** M8 · **Depends on:** FEAT-0034 · **Decision:** ADR-060
- [x] Client: the smoke of a fallen bandit camp is drawn above the army standing on it, which hid its start
- [x] Client: a pirate camp beaten on the world map goes up in smoke: it was in the last view and is gone from a place still in sight. One back in the fog does not smoke, nor one that went while the map was closed
- [x] Test: a beaten pirate camp, one lost in the fog, and a view from a minute ago
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 2026-12-27: 244 of 245 tests; the other, `a_bot_reaches_every_building_and_researches_every_node`, missed its day by luck and passed in 11 of 12 further runs (BUG-0021). Nothing it runs was changed
- [x] App: in the browser on a throwaway server, 2026-12-27, frame by frame: 27 units on a bandit camp with the smoke in front of them from its first moment; a level 2 pirate camp beaten, its smoke, and the army on its way home
- [x] Docs: CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** A camp beaten by another player in sight smokes as well. On the desktop with the released 0.1.14, on a throwaway server, 2026-12-28, frame by frame: 27 units on a level 12 bandit camp and a level 1 pirate camp, both with the smoke in front of the army. In the browser, 2026-12-28: pirates beaten by another player go up in smoke on the map of a player who sees them.

### CR-0035 · The server stops at once when told to
- **State:** Completed · **Milestone:** M8 · **Source:** the drill of FEAT-0015, 2026-12-27
- [x] In its container the server ignored the request to stop, and Docker killed it (exit 137) after up to ten seconds, at every deploy. It now listens for SIGTERM, takes no new requests, answers those it has, and ends. In the server and not `init: true` in the compose file, so it arrives with the image and a command in progress is finished
- [x] Test: a server told to stop while a player is connected and a command is waiting for its row answers the command, refuses new callers and ends
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 244 tests, 2026-12-27
- [x] App: `docker compose stop nw-server` with the production compose file under WSL, a player's push connection open, 2026-12-27: 0.5 s and exit 0
- [x] Docs: ARCHITECTURE §12 · CHANGELOG · CHECKLIST
- **Notes:** A stop during the start, before the server answers, still waits for Docker. **Not checked:** a deploy of the live server; the first one with this image still replaces a server that does not listen.

### BUG-0020 · A failed backup counts as a good one
- **State:** Completed · **Severity:** major · **Milestone:** M8
- [x] Cause and fix: in `backup.sh` the exit of `pg_dump | gzip` was gzip's, so when the database could not be read an empty dump was kept, "done" was logged, and dumps older than seven days were still deleted: a week of failures would have left no backup. With `pipefail` it now stops before deleting
- [x] `restore.sh` looks for the last line `pg_dump` writes before it drops or writes anything; `replace` with an empty dump would have dropped the game and restored nothing
- [x] Test: none automatic, the scripts need the container; before and after in the drill of FEAT-0015 with a wrong password, a dump from the first of the month, and the empty dump the old script had kept
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 243 tests, 2026-12-27
- [x] App: the drill
- [x] Docs: ARCHITECTURE §12 · CHANGELOG · CHECKLIST · GOTCHAS
- **Notes:** Found on 2026-12-27 by the drill. The scripts are mounted from the checkout the stack was started from, so the Mac has the fix only once that checkout is updated.

### FEAT-0016 · Client errors and reconnecting
- **State:** Completed · **Spec:** docs/ROADMAP.md → M8 · **Milestone:** M8
- [x] A failed request is shown and can be retried; the screen never stays stale without saying so
- [x] A lost push connection is reopened, and the state fetched again when it is back
- [x] Test: on the server, a client that reconnects after a restart gets the events from then on
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: browser client — stop and start the server while playing
- [x] Docs: ARCHITECTURE · CHANGELOG · CHECKLIST · GOTCHAS
- **Notes:** Done 2026-12-23. Found on reading: a failed request was already shown, a failed first load already had "Try again", and the push connection was already reopened every five seconds; but nothing said the server was away, and nothing was fetched when it came back. Added: the five-second session check now also tells whether the server answers; while it does not, the corner window says "No connection to the server. Trying again…"; when it does again, or when a dropped push connection opens again, the island and the map are fetched and old error lines cleared, and a failed first load is retried by itself. A failed command is not sent again by itself: the player repeats it, since the server may or may not have applied it and the fetch shows which. Test: `a_client_that_reconnects_after_a_restart_gets_the_events_from_then_on`. No client test: the screens cannot be driven without a window. Tried in the browser: with the map open the server was stopped (the notice appeared within ten seconds), started again, and 777 gold granted at once through the admin API; within ten seconds the notice and the error were gone and the gold showed, without signing in again. **Not tried by hand:** the desktop build; a dropped push connection with the server still reachable; a failed first load. Known: between a connection opening and the server registering it, an event can be missed for a few milliseconds; the map is fetched every five seconds anyway.

### FEAT-0017 · Logging and basic metrics
- **State:** Completed · **Spec:** docs/ARCHITECTURE.md §12 · **Milestone:** M8
- [x] Settle first what is wanted: which numbers, and read how (a log line, an admin screen, a metrics endpoint) — an admin screen, the owner, 2026-12-24; which numbers is ADR-032
- [x] `GET /api/admin/metrics` for admins only, and a Server tab in the admin client that shows it
- [x] Test: `an_admin_reads_what_the_server_counts_and_a_player_may_not`, `an_admin_sees_the_marches_on_the_map_and_the_steps_resolved`
- [x] App: admin client — the Server tab, on a throwaway server, 2026-12-28
- [x] A request id per HTTP call and a march id per march-loop step in the log, as the architecture says
- [x] Test: what is added is asserted; no password or token in any log line — `each_request_is_logged_under_its_own_id_without_its_secrets`, `each_march_step_is_logged_under_the_march_id`
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 193 tests, 2026-12-24
- [x] App: the log of a played session read through — a throwaway server, 2026-12-24
- [x] Docs: ARCHITECTURE · CHANGELOG · CHECKLIST
- **Notes:** The logging is built (ADR-030) and the numbers are on an admin screen (ADR-032). The route was tried against a real server on a throwaway database: 401 for nobody, 403 for a player, and for the admin six calls counted with the two refusals among them. The Server tab was seen on 2026-12-28 with its eleven lines. The log was read by hand on a throwaway server: sign-in, a refused sign-in, a password change, commands, a page and a missing file each gave one line, and no password, token or query string was in the log. A played session was then read through on a throwaway server (sign-ins, a new player, a grant, merges, fights, building the HQ, the map and a gathering march that arrived after eight minutes): 22 request lines, one march line, no secret. That run found the server silent in a build of the whole workspace, fixed by giving the log level in `main.rs` (see GOTCHAS). Not read: the production log on the Mac.

### FEAT-0018 · Balance pass with bots
- **State:** Completed · **Spec:** docs/DESIGN.md · **Milestone:** M8
- [x] Collect the findings: `docs/PLAN.md` under M3, M4 and M5, and the Notes of the M6 and M7 items
- [x] Propose changes to the default config and show what each bot measures before and after
- [x] Test: every milestone's exit bot still passes on the new defaults
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 191 tests, 2026-12-24
- [x] App: none — numbers only
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** Approved by the owner on 2026-12-24 (ADR-031). One change: buildings and research also cost food, half as much as gold (an upgrade node 100). The M5 bot, before (nine runs) and after (four): food held at hour four 7,900–9,600 → 2,900–4,100; gold held at hour four 30–380 → 30–80; everything reached after 4.2–13.1 hours (middle 6.6) → 4.7–7.6. The M3, M4, M7 bots are not touched by it and pass. The rule test of the HQ's price was changed to the new price. **Found and left for the owner:** (1) how long the M5 bot takes swings threefold on luck, because research upgrades need tech crates (15% a fight) and upgrades need build tools (30%), and the bot spends crates on second levels before every node has its first; (2) once everything is built, oil piles up as food did (12,900 after 13 hours); (3) a lost defence costs every idle unit, 30% of them for good (`defender_wounded_share` 0.7) — whether that is too harsh needs real players, the bots cannot tell. **The live server keeps its stored config:** new defaults reach only a new database; on `neowar.zacx.net` the admin saves the new numbers in the admin client.

### BUG-0001 · A tap on a menu button is also taken as a click on the island
- **State:** Completed · **Milestone:** M8
- [x] Ignore island clicks while the pointer is over a window, asked before each frame of where the pointer is now (`pointer_over_ui` in `main.rs`)
- [x] Test: none; the input system cannot be driven without a window
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 189 tests, 2026-12-24
- [ ] App: browser client with touch emulation — pick a building from the build menu; the placement stays armed
- [x] Docs: CHANGELOG · GOTCHAS
- **Notes:** Found in M4. The cause: egui's own answer about the pointer is a frame old, so a press that arrives on a button in one frame was the island's too, and cancelled a placement waiting for its tile. Tried in the built-in browser on a throwaway server with a mouse press that arrives on the button in one frame: before, an armed placement stayed armed (cancelled by the island, armed again by the button); after, each press switches it once (on, off, on, off), and a click on the island still opens a building and places one. The App box stays open because a real touch was not tried: that browser's clicks are mouse clicks, and a scripted touch did not behave like a finger.

### BUG-0002 · Grid lines are drawn over building sprites
- **State:** Completed · **Milestone:** M8
- [x] Draw buildings above the grid: the grid lines are sprites under everything, no longer gizmos
- [x] Test: none possible without a window
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 189 tests, 2026-12-24
- [x] App: browser client — a building shows no lines across it — the HQ, units and camps, on a throwaway server, 2026-12-24
- [x] Docs: CHANGELOG · GOTCHAS
- **Notes:** Found in M4. A 2D gizmo is drawn over every sprite, so the lines could not stay gizmos. As sprites they are 2 units thick in the world and thin out when the view is zoomed out. Not tried: the desktop build.

### BUG-0004 · Nothing can be pasted into a text field in the browser
- **State:** Completed · **Milestone:** M8
- [x] Let the browser handle key presses itself (`prevent_default_event_handling: false` on the window), so Ctrl+V raises the `paste` event the text fields listen for
- [x] Test: none possible without a browser
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 188 tests, 2026-12-23
- [x] App: browser client — text pasted into the name and password fields — the owner, on `neowar.zacx.net`, 2026-12-24
- [x] Docs: CHANGELOG · GOTCHAS
- **Notes:** Found by the owner on 2026-12-23 at the first sign-in on `neowar.zacx.net`. Tried in the built-in browser on a throwaway server: a Ctrl+V key press is no longer cancelled, and a `paste` event put its text into the focused name field. That browser cannot press a real paste, so the App box waits for a real Ctrl+V.

### FEAT-0019 · Drag a building to move it
- **State:** Completed · **Spec:** docs/DESIGN.md §3 · **Milestone:** M8
- [x] A press on a building that is released where it stands opens its panel, as before; dropped on other tiles it sends `MoveBuilding`
- [x] While it is dragged the building is drawn where it would land, outlined green or red by the same rule the server checks
- [x] Test: none possible without a window; the move rule itself is covered in `neowar-shared`
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 193 tests, 2026-12-24
- [x] App: browser client on a throwaway database — drag the HQ to free tiles, onto a unit, and click it without moving — 2026-12-24
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · GOTCHAS
- **Notes:** Asked for by the owner on 2026-12-24. Client only: the server already had the move. The Move button in the building panel stays. Tried in the built-in browser with scripted pointer events (its own drag does not reach the game): over free tiles the HQ sits there outlined green and the drop moved it on the server from (0,3) to (11,7); over units it is outlined red and the drop is refused with "That tile is occupied"; released where it stands it opens the panel. Not tried: a real mouse or finger, and the desktop build.

### FEAT-0020 · Units walk to a bandit camp, and marches look like units
- **State:** Completed · **Spec:** docs/DESIGN.md §4, §10 · **Milestone:** M8
- [x] Island: the units sent against a bandit camp walk to it, the battle report opens when they arrive, and the survivors walk back to their tiles
- [x] World map: the player's own march is drawn in its strongest unit's branch colour with its unit count, and every march has a small square ahead of it showing its direction
- [x] Test: none possible without a window; nothing in the rules or the server changed
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 193 tests, 2026-12-24
- [x] App: browser client on a throwaway database — attack a camp and watch the walk; send a march and look at its marker — 2026-12-24
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** Asked for by the owner on 2026-12-24, who chose these two out of the options offered (not chosen: gliding on a move or merge, and units walking off the island for a world march). Client only and for the eye only: the server still decides a bandit fight at once, and the client holds its answer for the 0.8 seconds of the walk. Another player's march shows no branch or count, because the server tells nothing about it. Tried in the built-in browser: four units seen in three pictures on their way to a level 4 camp, then the report, and the two survivors back on their tiles; a gathering march of three drawn green with "3" and its direction square, moving along its path. Not seen: the walk back itself (too quick for a picture), another player's march, and the desktop build.

### FEAT-0021 · A training queue of five
- **State:** Completed · **Spec:** docs/DESIGN.md §6 Training · **Milestone:** M8
- [x] Config: `training.queue` (5 by default, `#[serde(default)]`) — how many units of one branch can be ordered at a time
- [x] Rule: an order beyond the training places is paid at once and waits for the first place to come free; a `Training` order carries `starts_at` (`#[serde(default)]`)
- [x] Client: a waiting order says when it starts; the training panel shows how many are ordered and how many train at a time
- [x] Test: `orders_beyond_the_training_places_wait_their_turn_up_to_the_queue` (rules), and five orders across a logout in `training_started_before_logging_out_is_done_at_the_next_login` (server)
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 194 tests, 2026-12-24
- [x] App: browser client on a throwaway database — order five units in a Barracks and read the list — 2026-12-24
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** Asked for by the owner on 2026-12-24. What "five" counts was decided while building: ADR-033, interim. An order cannot be cancelled. The stored config on the live server has no `queue` and so reads as 5. Tried in the built-in browser: five Grunts ordered in a level 1 Barracks, the first counting down and the other four "waiting, starts in" a minute apart; a sixth refused with "The training queue is full."; the first then went to the reserve and the next began.

### FEAT-0022 · Units glide when moved or merged
- **State:** Completed · **Spec:** docs/DESIGN.md §3 · **Milestone:** M8
- [x] A unit dropped on a free tile or on a unit it merges with slides from where it was let go onto the tile, and the result is shown when it is there
- [x] Test: none possible without a window; nothing in the rules or the server changed
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 194 tests, 2026-12-24
- [x] App: browser client on a throwaway database — move a unit and merge two — 2026-12-24
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** Asked for by the owner on 2026-12-24. For the eye only: the client holds the server's answer for the 0.2 seconds of the slide. A drop the rules refuse still snaps back. Tried in the built-in browser with scripted pointer events: a unit dropped on a free tile stayed there, and one dropped on its twin sat on it for a picture before the pair showed as level 2. The slide itself is too quick for a picture; not tried with a real mouse or finger, or on the desktop build.

### BUG-0005 · Tab in the browser leaves the game instead of going to the next field
- **State:** Completed · **Milestone:** M8
- [x] The page keeps the Tab key from the browser (`web/index.html`), so the game moves to the next field
- [x] Test: none possible without a browser
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 194 tests, 2026-12-24
- [x] App: browser client — type the username, press Tab, type the password — 2026-12-24, on a throwaway server
- [x] Docs: CHANGELOG · GOTCHAS
- **Notes:** Found by the owner on 2026-12-24. It came with BUG-0004: since the browser handles key presses itself (so that Ctrl+V pastes), it also handled Tab and moved the keyboard off the canvas.

### FEAT-0023 · Stay signed in
- **State:** Completed · **Spec:** docs/ARCHITECTURE.md §7 · **Milestone:** M8
- [x] A "Stay signed in" tick box on the browser's sign-in screen keeps the username and the session token in the browser's storage; the password is never stored
- [x] At the next visit the game asks the server whether that session stands and opens the island, or shows the sign-in screen if it has ended
- [x] Signing out, or being signed out by the server, forgets it
- [x] Test: none possible without a browser; the server is unchanged
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 194 tests, 2026-12-24
- [x] App: browser client — sign in ticked and reload; sign out and reload — 2026-12-24, on a throwaway server
- [x] Docs: ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** Asked for by the owner on 2026-12-24 as "remember login and password"; offered three ways, the owner chose this one (ADR-034). Browser only: the desktop client keeps nothing. Tried: ticked, a reload opened the island without asking; after Sign out the storage was empty and a reload showed the sign-in screen. Not tried: a session that ended on the server while the page was closed (expiry, or a sign-in elsewhere).

### FEAT-0024 · A dock at the bottom of the screen switches between island and world
- **State:** Completed · **Milestone:** M8
- [x] A bar at the bottom centre of the screen holds one large button: "World" on the island, "Island" on the world map
- [x] The switch is gone from the corner window; Reports stays there
- [x] Test: none possible without a window; the server is unchanged
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 196 tests, 2026-12-24
- [x] App: browser client on a throwaway database — go to the world map and back with the dock — 2026-12-24
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** Asked for by the owner on 2026-12-24, "in a dock below", as war games of this kind have it. One button for now; the dock is where further screens would go. The label was centred on the button after the try; that last touch was not seen in the browser.

### CR-0003 · A trained unit takes a tile on the island
- **State:** Completed · **Spec:** docs/DESIGN.md §3 Reserve, §4 Training · **Milestone:** M8
- [x] `settle` puts a finished unit on the free tile nearest its training building; with no free tile it waits in the reserve
- [x] Test (shared): `a_trained_unit_stands_by_its_building_or_waits_in_the_reserve_when_the_island_is_full`; the training tests read the island instead of the reserve
- [x] Test (server): `training_started_before_logging_out_is_done_at_the_next_login` finds all five on the island
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 196 tests, 2026-12-24
- [x] App: browser client on a throwaway database — train a unit and see it appear by the Barracks — 2026-12-24
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** Asked for by the owner on 2026-12-24: a trained unit "automatically occupies space in the island or in the camp, dock, hangar". Read as: on the island when there is room, otherwise kept until the player places it (ADR-035, interim). Healed units still go to the reserve. Tried in the browser: a Grunt appeared on the tile beside the Barracks when its minute was up, with nothing in the reserve. Not tried by hand: a full island. Balance, for M8: trained units now defend against a raid without the player placing them.

### CR-0004 · The training queue belongs to each training building
- **State:** Completed · **Spec:** docs/DESIGN.md §4 Training · **Milestone:** M8
- [x] `Command::Train` names the building; an order without one goes to the building of its branch with the fewest orders
- [x] Each Barracks, Dock and Hangar trains as many at once as its own level and holds `training.queue` orders of its own
- [x] A trained unit stands by the building it was trained in
- [x] State: `Training.building` (`#[serde(default)]`); an order stored before counts for the first building of its branch
- [x] Test (shared): `each_training_building_has_its_own_places_and_queue`, with the two new refusals
- [x] Client: a building's panel orders in that building and counts its own orders
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 202 tests, 2026-12-24
- [x] App: browser client on a throwaway database — the first Barracks took five orders and refused a sixth ("The training queue is full."); the second then showed "0 ordered of 5", took an order and trained it at the same time as the first; the first's Grunts came to stand beside it
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-24, correcting FEAT-0021: "training queue is per building, not global". Supersedes the count in ADR-033 (ADR-038). Not tried by hand: a Dock or a Hangar, a building above level 1 (several at a time), the desktop build.

### CR-0005 · A wounded unit keeps its tile
- **State:** Completed · **Spec:** docs/DESIGN.md §3, §8 · **Milestone:** M8
- [x] State: `Wounded.tile` (`#[serde(default)]`); a tile with a wounded unit is not free for a unit or a building
- [x] Rule: a unit lost as wounded keeps the tile it stood on; healed, it stands there again instead of joining the reserve; the tiles move with the island when the HQ grows it
- [x] Test (shared): `a_unit_wounded_in_a_fight_keeps_its_tile_and_can_do_nothing` · `healing_charges_the_cost_and_returns_the_unit_to_its_tile_when_due`
- [x] Test (server): `wounded_units_are_healed_for_a_price_and_stand_on_their_tiles_again`
- [x] Client: a wounded unit is drawn on its tile in dark red with its level and "+", and cannot be picked up
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 202 tests, 2026-12-24
- [x] App: browser client on a throwaway database — four Grunts wounded in a lost fight stayed on their tiles in dark red ("1+"), and kept them when the HQ grew the island; dragging one did nothing; a unit dropped on one was refused ("That tile is occupied."); one healed and stood green on its own tile
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** Asked for by the owner on 2026-12-24 (ADR-039). A unit wounded before this has no tile and still joins the reserve when healed. Healing is still started from the Wounded list, not by clicking the unit. Not tried by hand: wounded navy or air units, the desktop build.

### CR-0011 · The Mint makes gold every second
- **State:** Completed · **Spec:** docs/DESIGN.md §4 · **Milestone:** M8
- [x] Config: `buildings.mint_gold_per_second` (0.25, a fraction, validated 0 to 1,000,000) replaces `mint_gold_per_minute`; a stored config without it reads the default
- [x] Rule: `mint_pays` pays the whole coins made up to now and keeps the time that made a part of one; `check` counts them, as the server's settle will; the Mint is no longer a timer the client fetches for
- [x] Test (shared): `the_mint_pays_gold_for_each_second_and_each_level` (a coin every four seconds, nothing lost over twenty one-second settles, level 2, a Mint switched off)
- [x] Test (server): `a_mint_built_before_logging_out_has_paid_at_the_next_login` expects 1,807 after 2 h 30.5 s
- [x] Client: the gold in the side pane counts up as the Mint makes it; the Mint's panel says what it makes a second
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 212 tests, 2026-12-25
- [x] App: browser client on a throwaway database — with a level 1 Mint the gold in the side pane went 4,497 → 4,499 → 4,507 over about half a minute with nothing clicked; through the API, 2 more gold after 8 seconds — 2026-12-25
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "For mint, please make the gold generate per second." The rate is mine (ADR-044): one coin a second for each level was tried first and flooded gold in the M5 bot.

### CR-0012 · Loot, drops, fields and research prices follow the level
- **State:** Completed · **Spec:** docs/DESIGN.md §5, §7, §10 · **Milestone:** M8
- [x] Config: default loot of bandits and pirates is a share of the training cost of their force (`camp_level`); rare-drop chances rise with the level
- [x] Config: `tech.level_factor` 1.6; fields hold twice as much, give four times as fast; `world.carry_per_level` 400
- [x] Test (shared): `default_loot_follows_what_the_force_costs_to_train`; the tech price, carry and loot-roll tests expect the new numbers
- [x] Test (server): the world tests keep the gathering numbers they were timed for in `walking_config`; every exit bot passes
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 212 tests, 2026-12-25
- [x] App: none — numbers only
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "please balance all generation, training, marching, loot, etc for the entire game with level of each training, building and research." What was changed, what was left and why is ADR-044. The M5 bot, eight runs on the final numbers: everything reached after 2.9–4.0 simulated hours (4.7–7.6 before); at hour four gold 7, food 1,788, oil 4,450 in the one run still going. Tried and dropped: the Mint at 1 a second for each level (gold 48,000 at hour five with food at zero; two runs in four did not finish in a day), and food at 25–35% (food 6,700–9,500 at hour four). **Left for the owner:** oil still piles up; XP for a fight, a field's rate and the single build tool a win drops do not grow with the level and need rule changes; nobody has played these numbers. The world map's numbers (fields, carry, pirates) are measured by no bot.

### CR-0013 · A build's new balance reaches a stored config
- **State:** In-Progress · **Spec:** docs/DESIGN.md §11, docs/ARCHITECTURE.md §4 · **Milestone:** M8
- [x] Config: `GameConfig::balance` (`#[serde(default)]`, 0 in stored configs) and `config::BALANCE` (1)
- [x] Server: at start a newest config behind the build's balance is followed by the defaults as a new version, and a line is logged
- [x] Test (server): `a_config_stored_under_an_older_balance_is_followed_by_the_new_defaults` (two restarts add one version; the old one is kept as it was)
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 212 tests, 2026-12-25
- [ ] App: the live server after the deploy — `GET /api/config` needs a sign-in, so the owner looks: the admin client's history shows a new version, and a march is fast
- [x] Docs: DESIGN · ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "you still not change march time in world map." The speeds were changed in the defaults (CR-0007) but the live server kept its stored config. This replaces whatever an admin tuned there with the build's defaults, once for each raise of `BALANCE`; the old versions stay in the history (ADR-043). It closes the open box of CR-0007 once seen on the live server.

### BUG-0013 · The M5 bot test failed now and then: it lost a fight it had judged safe
- **State:** Completed · **Milestone:** M8
- [x] Cause: the bot previewed each fight with seed 0 and took it when that came out without losses, but the server fights with a seed of its own and damage varies by 5% with the seed, so a narrow fight could be lost; the test asserts every fight is won
- [x] Fix (test only): the bot takes a fight when it comes out safe under each of 32 seeds. The assertion is unchanged
- [x] Test: `a_bot_reaches_every_building_and_researches_every_node` run six times in a row, all passed — 26 to 42 fights, all won, done after 2.4 to 3.0 simulated hours
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 228 tests, 2026-12-25
- **Notes:** Seen once, on GitHub's CI for `59db9a6` (34 of 35 fights won); the same commit passed on Forgejo, on the tag's run and locally. No game rule changed. A fight can still be lost in principle under a seed outside the 32, far less often. The bandit bot in `tests/bandits.rs` previews with one seed too, but does not claim every fight is won.

### BUG-0012 · The boxes along the top ran off the right edge instead of wrapping
- **State:** Completed · **Milestone:** M8
- [x] Cause: the boxes sat in a wrapping row, but a framed box has no width until it is drawn, so the row never knew one would not fit; with large amounts the last boxes were cut off
- [x] Fix: `Island::hud` measures each box's text and starts a new row itself
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 228 tests, 2026-12-25
- [x] App: a player with 1,000,000,000 of everything, in a 1024-wide browser, 2026-12-25 — every box in view on two rows, the rail below the second
- **Notes:** Seen on 2026-12-25 while trying FEAT-0030 with a player filled to the maximum. No test: it is layout, checked by eye.

### BUG-0011 · Many islands had no oil field in sight
- **State:** Completed · **Spec:** docs/DESIGN.md §10 Marches · **Milestone:** M8
- [x] Cause: fields are put on random cells of a 256×256 map; with 400 of a kind an island's sight (8 cells, about 200 cells of map) holds 1.2 on average, so about three islands in ten see none of a given kind, and nothing ever changed that for them
- [x] Config: `world.fields_near_island` (2, `#[serde(default)]`, at most 10; 0 leaves it to chance)
- [x] Rule (shared): `fields_near_islands` says what to add so each island has that many gold, food and oil nodes within `vision_radius`
- [x] Server: the populator's pass adds them, after the restock and counting what it placed
- [x] Test (shared): `every_island_gets_two_fields_of_each_kind_in_sight` · the world section refuses 11
- [x] Test (server): `every_island_has_fields_of_each_kind_in_sight`; the restock test sets the new number to 0 to stay about counts
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 225 tests, 2026-12-25
- [x] App: a throwaway server, 2026-12-25 — a new island had one gold, four oil and no food field within 8 cells; a minute later two of each (database query, not the screen)
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25, after BUG-0010 was live: "Still no oil resource in world map." BUG-0010 fixed a real fault but not this one. The live server was not looked at; the cause is the arithmetic above. The map ends up with more fields than the configured counts, by up to six for an island.

### FEAT-0030 · God Mode sets XP, level and research, and fills a player to the maximum
- **State:** Completed · **Milestone:** M8 · **Decision:** ADR-052
- [x] Server: `PUT /api/admin/players/{id}/xp` sets the total XP (the level follows); `PUT /api/admin/players/{id}/tech` sets the level of every research, refusing a node the live config does not have or a level above its highest, and ends a research under way
- [x] Net: `Client::set_xp`, `Client::set_tech`
- [x] Client: the Players form gains Level and XP (choosing a level puts the XP where that level starts), a row per research with its highest level, and "Fill in the maximum of everything"; one button, "Set all of this", sends the three requests
- [x] Test (server): `a_grant_appears_in_the_players_state` sets XP up and down and checks the level, sets every research to its highest and back to none, and is refused for a level too high, an unknown node and nobody; a player gets 403 on both routes
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 226 tests, 2026-12-25
- [x] App: the browser on a throwaway server, 2026-12-25 — an admin filled their own form to the maximum and set it; the island then showed level 20, 22,000 XP, 1,000,000,000 of each resource and every unlock research "Done"
- [x] App: the desktop, 2026-12-25, with the released 0.1.6 client on a throwaway server — another player's form loaded; Gold dragged to 63 by hand, set, and read back from the server; the admin filled to the maximum on the first click; the scroll bar at the window's edge
- [x] Docs: ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "add set XP and level in God Mode", "add also all research level for player in god mode", "i want to test the player to the max". Buildings are not set here: with the level and the resources a player upgrades them at once in the game. On the desktop with the released 0.1.14, on a throwaway server, 2026-12-28: another player's level and one research typed by hand, set, and seen by that player.

### FEAT-0029 · God Mode: an admin sets resources and edits settings in the game
- **State:** Completed · **Milestone:** M8 · **Decision:** ADR-051
- [x] Server: `PUT /api/admin/players/{id}/resources` sets a player's resources and items to exact amounts, in one transaction under the player's row lock; the role is checked by the same `Admin` extractor as every admin route
- [x] Net: `Client::set_resources`
- [x] Client: a "⚡ God Mode" button in the status bar, left of Settings, drawn only for an admin; its window has two tabs — Players (pick anyone, the admin included; the form starts from what they own; "Set these amounts") and Game settings (the live config as text; "Save as new version", checked before it is sent and again by the server)
- [x] Test (server): `a_grant_appears_in_the_players_state` now also sets exact amounts, down as well as up, and gets 404 for nobody; a player gets 403 on the new route
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 226 tests, 2026-12-25
- [x] App: the browser on a throwaway server, 2026-12-25 — the button shown to an admin; both accounts listed; a player's amounts loaded into the form; "Set these amounts" sent and answered 200; the settings loaded and saved as version 2
- [x] App: the desktop, 2026-12-25, with the released 0.1.6 client on a throwaway server — the button between Sign out and Settings, the window, both tabs
- [x] App: the button absent for a player — 2026-12-26, a player signed in to a throwaway server in the browser and on the desktop: only Sign out (and Settings on the desktop) in the bar
- [x] Docs: ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "For admin user, there is additional button on the left of settings button called \"God Mode\" with button, where it can change the gameplay settings, select user and itselft to set the amount of resources, etc". The open box: the browser pane's automation could not drag or type into a number field, so the amounts were sent unchanged. A player never sees the button because their role comes with their own sign-in; were they to call the route, the server refuses it (tested). The admin client keeps everything it had. On the desktop with the released 0.1.14, on a throwaway server, 2026-12-28: another player's gold typed by hand and set, a number in the settings changed and saved as version 2, a broken one refused with its line, and no button for a player (BUG-0022 found).

### BUG-0019 · A long price on a Heal button is cut at the window's edge
- **State:** Completed · **Severity:** minor · **Milestone:** M8
- [x] Cause and fix: the picture before the name (FEAT-0035) took the room a price of ten digits needs; the button now goes to the next line when it does not fit
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 243 tests, 2026-12-27
- [x] App: a long and a short price in Status
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** Found on 2026-12-27 while trying 0.1.13 on the desktop: "Heal for 25600 gold, 25600 food" lost its right edge. In the browser the same day: that price and one of seven digits stand under the name, two short ones beside it; the same on the desktop with the released 0.1.14, 2026-12-28. No test: it is layout only.

### FEAT-0035 · Pictures in the windows
- **State:** Completed · **Spec:** docs/ARCHITECTURE.md §10 · **Milestone:** M8 · **Depends on:** FEAT-0033
- [x] Script: a small sheet of every unit, building and camp, trimmed, for use beside text
- [x] Client: the picture beside the name in Status (build, training, reserve, wounded), the building window, the bandit camp, the stronghold, the march window, the list of reports and a battle report
- [x] Test: every picture is on the small sheet, and no more
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 243 tests, 2026-12-27
- [x] App: in the browser on a throwaway server, in Notes
- [x] Docs: ARCHITECTURE · CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-27 chose "Pictures in the windows". In the browser on a throwaway server, 2026-12-27: Status with units in training, buildings to build and wounded; the Camp, Barracks and Special Force Center windows; a bandit camp, the stronghold and a pirate camp with the units to send; the list of reports and a battle report with its hints. On the desktop with the released 0.1.13, 2026-12-27, with a real mouse: Status with a unit in reserve, a raid in the list of reports and its report, the Barracks, a bandit camp, and another player's island with its list scrolled by the wheel. **Not tried by hand:** a building under construction. Trying it brought two changes: with 21 kinds of unit a round of a battle report filled the window, so a round now gives picture, count and level, and the name is the hint; and the taller rows of the march window came within a line of pushing its button off a screen 768 high, so they scroll.

### FEAT-0034 · Art that moves
- **State:** Completed · **Spec:** docs/ARCHITECTURE.md §10 · **Milestone:** M8 · **Depends on:** FEAT-0033 · **Decision:** ADR-060
- [x] Script: every unit from behind, and three frames for rotors, flags, waves, fire and lights
- [x] Client: a unit faces the way it is dragged, walks or marches; pictures move; a flash where units merged, smoke where a camp fell
- [x] Test: every picture is on every sheet, from both sides; the four directions; what flashes and what smokes
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 242 tests, 2026-12-27
- [x] App: in the browser on a throwaway server, in Notes
- [x] Docs: ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** The owner on 2026-12-27 chose "Bring the art to life": units that face the way they move, small movements, and an effect for a merge and a fallen camp. In the browser on a throwaway server, 2026-12-27, recorded frame by frame: a tank and a carrier dragged in the four directions; three pairs merged at once, each with its flash; the walk to a bandit camp from behind, the smoke, and the walk back from the front; rotors, flags and waves; three marches gathering and coming home, each facing its way. On the desktop with the released 0.1.12, 2026-12-27, with a real mouse: a tank turned while dragged, the walk to a camp from behind and its smoke, the flash of a merge, and a march up the world map from behind. The units crowded on the camp hide the start of its smoke.

### FEAT-0033 · Art for units, buildings and the maps
- **State:** Completed · **Spec:** docs/ARCHITECTURE.md §10 · **Milestone:** M8 · **Decision:** ADR-059
- [x] A script that draws the sheet: 19 unit looks, 14 buildings, bandits, pirates, two islands, five fields and the plate under a number
- [x] Client: the island and the world map drawn from it, on one mesh of land in the sea; numbers above every picture
- [x] Test: every picture in the list is on the sheet and no more; units called Submarine, Carrier, Mech, Helicopter or Stealth look like it
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 240 tests, 2026-12-27
- [x] App: in the browser on a throwaway server, in Notes
- [x] Docs: ARCHITECTURE · PROPOSAL · README · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-27 chose "Toy models" over round tokens and pixel art, and "A few looks per branch". Six or seven each and not five, so that a look fits the names of its levels. Seen in the browser: an island with every building and every look, wounded, in training, away on a march, a beaten camp; a drag and merge; zoomed in and out; the world map with a march. In a packed army a unit first hid the number of the one behind it, so numbers are now drawn above every picture. On the desktop with the released 0.1.11, on a throwaway server, 2026-12-27: the same island with a real mouse, a merge and zoom, and on the world map another player's island and march, a gem and a pearl field, an emptied field, and a march of our own.

### BUG-0018 · A click on the world map leaves two windows open
- **State:** Completed · **Severity:** minor · **Milestone:** M8
- [x] Cause and fix: on the island a click on the ground closes every window; on the world map it leaves a battle report and the Research window open
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 238 tests, 2026-12-27
- [x] App: both windows closed by a click on the world map
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** Found on 2026-12-27 while trying 0.1.10 on the desktop: the report was seen to stay; that Research does is read from the code. Fixed the same day: the click clears both as well. In the browser, on the world map, a report with the Reports list, and then Research, each closed on a click on the ground, and a click on a pirate camp still opened its window. No test: the client's input has none.

### FEAT-0032 · An endless stronghold
- **State:** Completed · **Spec:** docs/DESIGN.md §7 · **Milestone:** M8 · **Decision:** ADR-058
- [x] Config: `bandits.stronghold`: the player level it opens at, its force, the growth a stage, gems and pearls; validated, and the default in a stored config without it
- [x] State and rules: a counter of stages beaten, 0 in a stored island; `AttackStronghold`, refused below the level and for the same reasons as an attack on a camp; shared tests for the refusals, a defeat, three stages in a row, the replay, and a stage no force beats
- [x] Test: on the server, a stage is paid once, its report kept, and the next attack is on the next stage after a new login
- [x] Client: a Stronghold strip on the rail with the stage, its force and bonus, the payment and the units to send; the report names the stage
- [x] Test: the month bot, in Notes
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 238 tests, 2026-12-26
- [x] App: a stage won and one lost in the browser on a throwaway server, and the strip below level 20
- [x] Docs: DESIGN · ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-26 chose "Endless stronghold" and "Gems and pearls". Level 20, the force, the tenth, the 10 and 10 and the place on the rail are mine and interim (ADR-058). The month bot, two runs, attacking only when sure to lose at most seven units: everything on day 28 and 30; the first stage on day 22, ten or eleven by day 28, eleven and twelve a week after everything is at its highest. A player who accepts more losses gets further. In the browser: below level 20 the panel says when it opens; sixteen units of level 13 beat stage 1 (four wounded, 10 gems and 10 pearls) and the twelve left lost stage 2; the Reports list, which first called both "Bandit camp (Lv 0)", names the stages. On the desktop with 0.1.10, on a throwaway server, 2026-12-27: a full force of 28 at levels 13 and 14 beat stages 1 to 10 in a row, the first eight without a loss, ten wounded by the end of the tenth, 100 gems and 100 pearls; the eighteen left lost stage 11 (8 wounded, 4 dead); the Reports list names all eleven.

### CR-0034 · The battle report shows the reader's bonuses
- **State:** Completed · **Spec:** docs/DESIGN.md §6 · **Milestone:** M8
- [x] Client: under the first line of a report, what research and the hero added to the attack and hit points of the branches that fought; nothing when nothing was added
- [x] Test: a client test for no bonus, a branch that was not there, and both figures
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: a fight with a bonus in the browser on a throwaway server
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-26 chose "Two small client fixes". Only the reader's own bonuses are named: an enemy's would give their research away. Mine and interim. In the browser a player with research for both read "Your bonuses: army +26% attack, +15% hit points." On the desktop with 0.1.10 the same line shows, and with 0.1.11 in a raid's report from the defender's side. With Sergeant Stone leading, in the browser, 2026-12-28: "army +36% attack, +20% hit points".

### BUG-0017 · The Research window goes under the side rail in a narrow window
- **State:** Completed · **Severity:** minor · **Milestone:** M8
- [x] Cause: the window is as wide as its longest row. In a window 1,024 wide the price of Special Weapons at level 5 left too little room, and the window was pushed left to stay on the screen
- [x] Fix: the effect's words are shorter ("+4% army attack per level"), so the longest row fits
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: the window at 1,024 wide in the browser with that price in it
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** Found while trying FEAT-0031. At 1,024 wide the window ends about 28 pixels short of the edge with the level 5 price in it. A list bounded to the room beside the rail was tried first and dropped: it hid the prices behind sideways scrolling. **Left open:** a window narrower than about 1,000 would still push it under the rail.

### FEAT-0031 · Special weapons, paid in gems and pearls
- **State:** Completed · **Spec:** docs/DESIGN.md §5 · **Milestone:** M8 · **Decision:** ADR-057
- [x] Config: `gems` and `pearls` on a research node, 0 in a stored one without them; three default nodes, one for each branch, +4% attack a level, five levels, 20 gems and 20 pearls times the level; `BALANCE` 7
- [x] Rules: research takes the gems and pearls, and is refused when either is short; shared tests for both refusals, the price, the bonus on top of Weapons, and a stored node
- [x] Client: the research window's price names gems and pearls
- [x] Test: the month bot buys them first, in Notes
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 235 tests, 2026-12-26
- [x] App: in the browser on a throwaway server: the three nodes listed with their gems and pearls, the army's bought by a click (20 of each gone, five minutes on the timer), the navy's and air force's greyed out without their branch
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-26 chose "Special weapons" and "Modest". The levels, the 4% and the prices are mine and interim (ADR-057). First built as ten levels of 2%, which put everything on day 33. The month bot now, four runs: HQ 10 on day 21, 22, 22, 23; everything on day 29, 30, 30, 30; about 600 gems and 500 pearls left at the end where it was 1,200. **Seen:** in a window 1,024 wide the longer price of level 5 pushes the research window about 7 pixels under the side rail. On the desktop with 0.1.9, on a throwaway server: the price shows, the click took 20 gems and 20 pearls, and it finished after five minutes. The battle report does not show the bonus, so the fight after it proves nothing about the 4%; the shared tests do.

### CR-0033 · The XP table after pirates near home
- **State:** Completed · **Spec:** docs/DESIGN.md §7 · **Milestone:** M8 · **Decision:** ADR-056
- [x] Config: default XP for levels 16 to 20 raised to 23,000, 31,000, 41,000, 54,000 and 70,000; `BALANCE` 6
- [x] Test: the month bot, in Notes
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 233 tests, 2026-12-26
- [x] App: none — numbers only
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-26 chose "Slow the climb" after CR-0032 brought HQ 10 to day 15 to 19. The figures are mine and interim (ADR-056). The month bot, four runs: HQ 10 on day 20, 20, 21, 23; everything on day 26, 26, 27, 28. A player's level between 22,000 and 70,000 XP can fall by one or two.

### CR-0032 · A pirate camp near every island
- **State:** Completed · **Spec:** docs/DESIGN.md §10 · **Milestone:** M8 · **Decision:** ADR-055
- [x] Config: `world.pirates_near_island` (1, at most 10) and `world.pirate_refresh_minutes` (60, at most 10,080; 0 never), both with a default for a stored config and both validated
- [x] Rules: `world::pirates_near_islands` and `world::pirates_for` in `neowar-shared`, pure, with the seed as an argument; a shared test for what is added, what counts as there, the levels and the off switch
- [x] Server: the populator makes the camps up when the interval has passed, reading each owner's level inside its transaction; a server test across two hours with a beaten camp and a stronger owner
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 233 tests, 2026-12-26
- [x] App: a throwaway server with one new player, whose only camp in sight was of level 4: after the server's next start a camp of level 1 stood in sight as well, in the database and in what the player is sent. No screen changed, and none was opened
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** The owner on 2026-12-26 chose "Pirates that do not run out". One camp, the hour and the level rule are mine and interim (ADR-055). **My first build was wrong and measured as such:** three camps of the owner's best level put level 20 and HQ 10 on day 12. The month bot as released, six runs: everything on day 26, 27, 29, 29, 30 (one stopped early), 64 to 135 camps beaten. With one camp of spread levels, six runs: HQ 10 on day 15, 16, 17, 17, 17, 19; everything on day 25, 25, 26, 26, 27; 131 to 187 camps beaten by day 24. Two runs of the bot stopped on Windows error 10048, the test machine out of sockets (GOTCHAS, Testing), not on a rule. Two tests that count what the populator adds now switch the new number off, as they already did for fields. **Left open:** HQ 10 comes about three days sooner than CR-0031 measured; a new island waits up to an hour for its camp.

### CR-0031 · Bandit and pirate camps above level 10
- **State:** Completed · **Spec:** docs/DESIGN.md §7 · **Milestone:** M8 · **Decision:** ADR-054
- [x] Config: default bandit levels 11 to 20 (units of level 5 to 12, six to fourteen of them) and pirate levels 11 to 14; loot above level 10 rises by a fifth a level instead of following the force's cost; the top of the XP table raised to 58,000 for level 20; `BALANCE` 5
- [x] Rules: none — a camp already comes back at a level by the player's, up to as many levels as the config holds
- [x] Test: the month bot before and after, in Notes; every exit bot still passes; three shared tests that held ten levels as the default expect the new table (a camp slot of level 21 is refused, camps come back at 18 to 20 for a player at the top, pirates are placed at levels 1 to 14)
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 231 tests, 2026-12-26
- [x] App: none — numbers only
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-26 chose "Stronger camps late on". The forces, the fifth a level and the XP figure are mine and interim (ADR-054). The month bot, three runs each: before, 18 safe wins a day throughout; after, about 13 a day from day 4 to day 16 and 18 again at the very top. With the XP table of CR-0030, level 20 came on day 16 to 20 and everything on day 26 to 27; with the top raised to 58,000, HQ 10 on day 19, 20, 21 and everything on day 26, 27, 27. On the desktop with 0.1.9, on a throwaway server: a camp set to level 12 stood as six units of level 6, was beaten by sixteen of level 13 without a loss, paid 120 XP, and counted down half an hour. **Left open:** pirates in sight still run out; at the very top every island camp is safe again.

### CR-0030 · Balance for a month of steady play, and what gems and pearls are for
- **State:** Completed · **Spec:** docs/DESIGN.md §7, §9 · **Milestone:** M8 · **Decision:** ADR-053
- [x] A bot that plays towards the top of the game as a steady player would: three sittings of twenty minutes a day, island and marches (`tests/month.rs`, ignored in the gate: it measures, it does not assert)
- [x] Measure the numbers as they are: the day each stage is reached, where it stalls, what piles up — four runs on 2026-12-26, in Notes
- [x] Propose the changes for the owner to approve — the owner chose "Stretch the climb" and "Price by level" on 2026-12-26
- [x] Config: the XP table keeps its first three levels and rises to 50,000 for level 20 (was 22,000); a hero costs 25 gems (was 3); `BALANCE` 4, so a stored config takes them
- [x] Test: every exit bot still passes; two tests that held the old defaults expect the new ones (9,000 XP is level 13; a hero is refused at 24 gems); the month bot, three runs after: HQ 10 on day 18, 20 and 24, everything on day 26, 28 and 36
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 231 tests, 2026-12-26
- [x] App: none — numbers only
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-26 chose the balance pass, "About a month" for how long a steady player takes to reach the top, and "Gems and pearls" as the other thing to settle. Mine, and interim until the owner says otherwise: a steady player is one hour a day in three sittings (08:00, 13:00, 20:00); the top is player level 20, the HQ and every building it allows at level 10, and every research node at its highest level. Unit levels are not part of the top: each level doubles the price, so they have no end worth timing; the bot reports the best unit it holds. **Measured on the 0.1.7 defaults, four runs:** everything at its highest level on day 27, 28, 29 and 29. But player level 20 and HQ 10 come on about day 10, and a unit at the cap of 14 on day 10 or 11; from then to the end the bot only waits for research (one node at a time, 120 levels) and the last building levels. Every island camp is safe at every sitting (18 wins a day, all four runs); pirates in sight run out (42 to 135 beaten in a run, almost none after day 15). Gold piles up at the end in two runs (to 900,000) while food and oil are short; in the other two oil piled up instead. Gems and pearls arrive at about 38 a day each and reach about 1,100 each; all four heroes together cost 12 gems and a conversion costs 1 gem and 1 pearl at any level, so nearly all of it is never spent. **My mistake in the question put to the owner:** a conversion already cost the unit's level in gems and in pearls; I said it cost 1 of each at any level. So "price by level" changed only the heroes. **Left for the owner:** the late game has little to fight (every island camp is safe from early on, pirates in sight run out); gems and pearls still pile up, about 1,200 each at the end; a player's level can fall under the new table; the live server's config is replaced by the defaults at its next start (ADR-043).

### BUG-0016 · A recall refused as "already on its way home" kept the march locked for a moment
- **State:** Completed · **Milestone:** M8
- [x] Cause: as BUG-0008, in the branch beside it: `recall` answered `march_returning` while its transaction still held the march's row lock, which a dropped SQLx transaction gives up a moment later; the march loop skips a locked march
- [x] Fix (server): `recall` gives up its transaction before that answer too (`world.rs`)
- [x] Test (server): `a_recalled_march_turns_around_where_it_is` is the test that failed; it passes, and could not be made to fail here
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 231 tests, 2026-12-26
- **Notes:** Found by Forgejo's run 61 for `083f463` (the raise to 0.1.7) on 2026-12-26: the loop resolved 0 marches where the test expected 1, right after the refused recall. The same commit passed on Forgejo's run 62 (the tag) and on GitHub. Because run 61 failed, that commit was not deployed: the live server stayed on `7c68090`, which differs only in the version number. In the game the loop would take the march on its next pass.

### BUG-0015 · A lost connection was not said by a toast
- **State:** Completed · **Milestone:** M8
- [x] Cause: CR-0027 promised a warning toast for a lost connection, but the notice was only a line inside the Status panel, which is shut after the first click on the ground
- [x] Fix (client): while the server cannot be reached, "No connection to the server. Trying again…" is the warning toast at the bottom right; it leaves when the server answers again. The line in the Status panel stays
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 231 tests, 2026-12-26
- [x] App: the desktop on a throwaway server, 2026-12-26 — the server stopped: the toast appeared within ten seconds, in the warning colour; the server started again: the toast was gone
- [x] App: the released 0.1.7 on the desktop, 2026-12-26 — the same toast with the server stopped
- [ ] App: the browser
- **Notes:** Found on 2026-12-26 while trying CR-0027's warning toast by hand; the owner chose to fix it. No new test: that a warning stays while it is true and leaves after is CR-0027's test, and this change only feeds it. While there is no connection the toast says that instead of an earlier error.

### BUG-0014 · An island window stayed open on the world map
- **State:** Completed · **Milestone:** M8
- [x] Cause: the bandit-camp window and a building's window are drawn whenever one is chosen, whichever view is shown
- [x] Fix (client): switching to the world map closes both
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 231 tests, 2026-12-26
- [x] App: the desktop on a throwaway server, 2026-12-26 — a camp's window opened on the island, gone on the world map, and still gone back on the island
- [x] App: a building's window — the released 0.1.7 on the desktop, 2026-12-26: the HQ's window opened on the island, gone on the world map, and still gone back on the island
- [ ] App: the browser
- **Notes:** Found on 2026-12-26 during the by-hand checks; the owner chose to fix it.

### CR-0029 · Icons on the rail's strips
- **State:** Completed · **Milestone:** M8
- [x] Client: a house on Status, a microscope on Research, an envelope on Reports, each before the word; the strips are 132 wide instead of 112
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 228 tests, 2026-12-25
- [x] App: the desktop on a throwaway server, 2026-12-25 — the three icons seen on the rail
- [ ] App: the browser; "Reports (n)" with unread raids
- **Notes:** The owner on 2026-12-25 with CR-0024: "(with icon later)", then chose it as the next step. The icons are glyphs from the fonts egui already carries, so nothing is added to the build. A clipboard was tried for Reports first and looked like a price tag in that font.

### CR-0028 · A click on the ground closes the Status panel too
- **State:** Completed · **Milestone:** M8
- [x] Client: a left click on the island or the world map shuts the Status panel, as it already shut the others; it opens again by hovering or clicking its strip on the rail
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 228 tests, 2026-12-25
- [x] App: the browser on a throwaway server, 2026-12-25 — the panel open after signing in, gone after a click on empty ground
- [x] App: the desktop, 2026-12-25, with the released 0.1.6 client on a throwaway server — a click on the island closed the panel
- [x] App: the same on the world map — the desktop, 2026-12-26: Status opened on the map, a click on the sea closed it
- **Notes:** The owner on 2026-12-25: "why when right anywhere on the screen, the status dialog not close?", then "yes, do it". It still starts open after signing in. A right click only moves the view and closes nothing, as before.

### CR-0027 · Notices as toasts at the bottom right, moved by springs
- **State:** Completed · **Milestone:** M8
- [x] Client: `toast.rs` — a stack at the bottom right above the bar, the newest on top; a new toast rises from below, one that has been shown six seconds steps back and leaves off the right edge while fading, and those above settle down; each movement is a damped spring that overshoots once. At most five at a time. A warning (a refusal, a lost connection) is a toast in the warning colour that stays while it is true
- [x] The strip above the dock (CR-0024) is gone; what it said is said by toasts
- [x] Test (client): the spring overshoots and comes to rest; a long frame does not throw it away
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 228 tests, 2026-12-25
- [x] App: the browser on a throwaway server, 2026-12-25 — "Battle lost" as a toast at the bottom right above the bar; at the bottom left, before the move, one toast rising and settling and two stacked with the newer on top
- [x] App: the desktop, 2026-12-25, with the released 0.1.6 client on a throwaway server — "Battle won" at the bottom right of the window, gone after about six seconds
- [x] App: three at once, the newest on top — the desktop, 2026-12-26
- [x] Tests: a sixth toast sends the oldest away; a toast leaves to the right when its time is up; a warning stays while it is true and leaves after — three tests that draw the stack with no window, 2026-12-26 (231 tests in the gate)
- [ ] App: the leaving to the right, a warning toast and five at once seen by eye. The leaving is under half a second and no screenshot caught it; a refused command could not be provoked by hand (the buttons that would be refused are disabled), and "No connection to the server" is a line in the Status panel, not a toast
- **Notes:** The owner on 2026-12-25: "Make the notification as a toast notification on the left bottom, appear from bottom and disappear to the right. use spring for easing in and out.it can be multiple toast that line up from bottom to top, where top is the latest", then "sorry, make the toast on the right bottom". My choices, open to change: six seconds, five at most, a small step back before leaving.

### CR-0026 · Sign out in the status bar, on the desktop and in the browser
- **State:** Completed · **Milestone:** M8
- [x] Client: the status bar is drawn by the game itself, so the browser has it too: the version on the left; in the right corner Settings (desktop only), then "🚪 Sign out" while signed in, then the update notice
- [x] Client: the Sign out button is gone from the Status panel
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 226 tests, 2026-12-25
- [x] App: seen and used in the browser, 2026-12-25 — the bar with the version and "Sign out"; a click went back to the sign-in screen, where the button is gone
- [x] App: the desktop, 2026-12-25, with the released 0.1.6 client on a throwaway server — the button in the bar; a click went back to the sign-in screen
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25: "put the sign out button with icon on the right bottom cornet beside settings button in web and client app." The browser has no Settings (it only ever held updates), so there Sign out stands alone in the corner. The icon had to be one the game's fonts hold: the usual power sign is in none of them.

### CR-0025 · Every victory gives some of everything
- **State:** Completed · **Spec:** docs/DESIGN.md §7 Loot · **Milestone:** M8 · **Decision:** ADR-050
- [x] Config: `LootTable.build_tools` and `.tech_crates`, ranges given with every victory (`#[serde(default)]`, validated min ≤ max); the old chances now add one more and are 0 in the defaults
- [x] Config: the default tables of bandit camps and pirate camps give 1 to 1 + level/2 build tools, 1 to 1 + level/3 tech crates, 1 to 1 + level/4 gems and 1 to 1 + level/5 pearls, always; `BALANCE` 3, so every server takes them at its next start
- [x] Rule: `roll_loot` adds the two ranges, after the rolls it made before
- [x] Test (shared): `every_victory_gives_some_of_everything_within_the_table` · `the_chances_of_a_loot_table_still_add_one_more_sometimes` · the default-loot test · a breaker for the new range
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 226 tests, 2026-12-25 (the M5 bot among them)
- [x] App: a throwaway server, 2026-12-25 — two bandit fights through the API each gave gold, food, oil, 1 gem, 1 pearl, 1–2 build tools and 1 tech crate
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "add also when fighting pirate/bandit in world map, player can receive random build tools, tech crate also. Every battle must receive random gold, food, oil, pearl, gems, build tool, pearls, the different is the rarity amount". Pirates already could drop tools and crates, by chance; now every win does. Balance, for M8: gems and pearls were a 5% and 2% chance at level 1 and are now certain, so they arrive ten to fifty times faster; nothing is priced in them yet beyond what the design lists. Not tried: a pirate fight on the world map by hand (the same table type and the same roll). Taking the new balance replaces a config an admin edited on the live server with the defaults, as ADR-043 says.

### CR-0024 · A rail for Status, Research and Reports, and a status strip
- **State:** Completed · **Milestone:** M8
- [x] Client: a rail down the left with a strip each for Status, Research and Reports (text for now; icons later). Hovering over a strip shows its panel beside the rail while the pointer stays on the strip or the panel; a click keeps it open, a second click shuts it. One panel at a time
- [x] Client: the Status panel is the former corner pane; Research and Reports open beside the rail in place of the bottom of the screen; the Reports strip counts unread raids
- [x] Client: a status strip above the dock says for ten seconds what happened: training completed, research completed, a battle won or lost, a march come home; refusals and connection trouble are said there too, since the Status panel may be shut
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 225 tests, 2026-12-25
- [x] App: the desktop client on a throwaway server, 2026-12-25 — Status shut by a click; Research and Reports shown by hovering; a research started from the hovered panel; "Research completed: Command" on the strip 45 seconds later
- [ ] App: the strip's other lines (training, battle, march home, a refusal), the unread count
- [x] Docs: CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "On the left sidebar, make a rail title for report, research, status as a strip bar (with icon later). User can hover or click on it to see the information. For status, add a status strip on the middle bottom to display any new information such as training completed, battle ended (win or lose), gathering return, etc". What finished is worked out in the client by comparing the state that arrives with the one before (ADR-049): the server sends no such events. "A march came home" does not say which or what it brought. Hovering does nothing on a touch screen: there a tap keeps the panel open.

### CR-0023 · Level and resources float along the top
- **State:** Completed · **Milestone:** M8
- [x] Client: a row of boxes along the top from the left: Level and XP (tinted), then Gold, Food, Oil, Build Tools, Tech Crates, Gems, Pearls; each box has the name in one column and the number in the other; the row wraps on a narrow screen and the rail sits below it
- [x] Client: the same two lines are gone from the Status panel
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 225 tests, 2026-12-25
- [x] App: the desktop client on a throwaway server, 2026-12-25 — seen on the island and on the world map; gold counting up with the Mint
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25: "Make a floating resource amount (gold, food, oil, build tools, tech crate, gems, pearl) on the top of the page, with 2 column box style" and "Add also floatin Level and EXP on the top left". "2 column box" was read as one box for each, with a name column and a number column. Not seen: the row wrapping on a narrow screen.

### CR-0022 · Dragging the ground moves the view
- **State:** Completed · **Milestone:** M8
- [x] Client: a left-button drag that starts on open ground moves the view, on the island and on the world map; one that starts on a unit, a building, a camp or something a march can go to does what it did. Right and middle drag still move the view
- [x] Client: the view moves by what the pointer moved in the window, no longer by the mouse's raw movement
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 225 tests, 2026-12-25
- [x] App: the desktop client on a throwaway server, 2026-12-25 — the island and the world map each dragged by the ground and seen to move with the pointer
- [x] Docs: CHANGELOG · CHECKLIST · GOTCHAS
- **Notes:** The owner on 2026-12-25: "in world map and island, when zoom in, user can navigate to other area by dragging a mouse." It works at any zoom. Found while trying it: with raw mouse movement a scripted drag threw the view far off the island (GOTCHAS). Not tried: a finger drag in the browser (BUG-0001 is still open), the wheel zoom together with a drag.

### CR-0021 · Title case in the research status
- **State:** Completed · **Milestone:** M8
- [x] Client: the status column of the Research window reads "Done" and "Level 1 of 10"
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 225 tests, 2026-12-25
- [x] App: seen in the Research window — 2026-12-25, "Done" and "Level 0 of 10"
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25: "Please use title case in research status such as Done, Level 1 of 10, etc". Two words of text changed; the window was not opened afterwards (it needs a server and an island with a Research Center). The price on the button ("…, 2 tech crate(s), 5:00") was left as it is.

### CR-0020 · A status bar with the Settings button and the update notice
- **State:** Completed · **Milestone:** M8
- [x] Client (desktop): a bar 40 high along the bottom of the screen: the version on the left; on the right a larger "⚙ Settings" button and, when there is one, "⬇ Update to X" (opens Settings), the download in progress, or "Update failed"
- [x] Client: the dock, the Research, Reports and World map windows sit above the bar (`ABOVE_BAR`); the browser build has no bar and keeps its places
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 225 tests, 2026-12-25
- [x] Client (desktop): in the Settings window the text and buttons are a quarter larger and the update form stands on its own blue background
- [x] App: the desktop client, 2026-12-25 — the bar with the version and the Settings button seen on the sign-in screen; the Settings window opened from it, with the update form on its background ("This is the newest version")
- [x] App: the dock above the bar on the island — seen 2026-12-25
- [ ] App: the update notice in the bar
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25: "make settings button with icon, and make it slight bigger also. Add the settings button and update in a bar like status bar", then "form in settings update also make it in different background color and slightly bigger button and label". The open box: a build from this tree is the newest version, so it shows no notice; it is first seen when a 0.1.4 client meets a newer release. The island screen was not opened (it needs a server). The bar covers the bottom 40 points of the island and the map.

### CR-0019 · A larger sign-in panel
- **State:** Completed · **Milestone:** M8
- [x] Client: on the sign-in and change-password screens the panel is 460 wide and its title, labels, fields and buttons are half as large again (`larger`); the pane beside the island is unchanged
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 225 tests, 2026-12-25
- [x] App: the desktop client, 2026-12-25 — the sign-in panel seen at the new size
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25: "Make the login panel slightly bigger, bigger label, input box, password box, button, etc". Not looked at: the change-password screen, the browser build (it has the "Stay signed in" box and no Server field), a narrow phone screen (460 wide is more than a phone's 375).

### CR-0018 · A restart refreshes the map and the bandit camps
- **State:** Completed · **Spec:** docs/DESIGN.md §10 · **Milestone:** M8
- [x] Server: at its start, before the first pass, every gold, food and oil field nobody is gathering from is filled, and every beaten bandit camp on every island is back (`world::refresh_at_start`); a failure is logged and the server starts all the same
- [x] Test (server): `a_restart_fills_the_fields_and_brings_the_bandits_back`
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 225 tests, 2026-12-25
- [x] App: a throwaway server, 2026-12-25 — all 1,263 fields set to nothing and a camp beaten, then the server restarted: no gold, food or oil field was empty and all six camps stood (database query)
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "Make sure when server restart also refresh all resource and bandit in world map and island as well." Pirate camps on the world map need nothing new: a beaten one is replaced within a minute at any time. Every deploy is a restart, so every deploy brings the bandit camps back early: free fights for whoever is playing (ADR-048).

### BUG-0010 · The fields near an island died out
- **State:** Completed · **Spec:** docs/DESIGN.md §10 Marches · **Milestone:** M8
- [x] Cause: a field gathered to nothing was deleted, and the populator put its replacement on a random cell of the whole map; the 15-minute refill (FEAT-0028) only tops up fields that still exist, so around an active island the fields went one by one
- [x] Fix: an emptied gold, food or oil field stays where it is, holding nothing, until the next refill (`WorldConfig::refills`); no march can be sent to an empty field, and one that arrives at it turns home. Gems and pearls, which are not refilled, are still removed when emptied, and so is any field when `node_refresh_minutes` is 0
- [x] Client: an empty field is drawn faded, and its hint says when fields fill up; every field carries the first letter of what it gives, and oil fields are violet instead of a dark grey that could hardly be seen on the map
- [x] Test (server): `an_emptied_field_stays_until_it_fills_up_and_holds_one_march_at_a_time` (was `a_node_is_gone_once_emptied…`: the expectation changed with the rule) · `a_gems_node_is_gone_once_emptied`
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 222 tests, 2026-12-25
- [x] App: browser client on a throwaway database, 2026-12-25, refill every 2 minutes — an oil field set to nothing was faded, said "emptied. Fields fill up again every 2 minutes", took no march on a click, and held 7,904 and later 7,275 after the server's next refills. Not tried: a march emptying a field, the live server
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25, after FEAT-0028 was live: "resource in world map still not refresh, especially oil." Not checked on the live server (I do not sign in there); the cause is read from the code. Fields that already vanished from around an island are not brought back by this: the populator has long since put them elsewhere.

### CR-0017 · A hint at the pointer says what is under it
- **State:** Completed · **Spec:** docs/DESIGN.md §3 · **Milestone:** M8
- [x] Client: the text the side pane showed for what is under the pointer (a unit, a building, a bandit camp, a tile kept for training; on the world map an island, a pirate camp, a field) is drawn in a small frame beside the pointer; a building's hint also says what it does at its level
- [x] Not shown while a unit or building is dragged, or while the pointer is over a window
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 222 tests, 2026-12-25
- [x] App: browser client on a throwaway database, 2026-12-25 — hints seen beside the pointer for the HQ (with what it does), a Rifleman, a bandit camp, a defeated camp, and on the world map a gold and an oil field. Not tried: a tile kept for training, a pirate camp, another island, the desktop build
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25: "Make a tooltip/hint when user hover to building, unit and etc, to show what it is." The side pane keeps its line as well. No test: it is drawing only. A finger has no hover, so on a touch screen there is no hint.

### CR-0016 · One merge merges every pair of the same units
- **State:** Completed · **Spec:** docs/DESIGN.md §3 Units · **Milestone:** M8
- [x] Rule: `Command::MergeAll { from, to }` merges the pair as `Merge` does, then pairs up the other idle units of the same branch, level and special flag in the order of their ids; `Merge` itself is unchanged
- [x] Test (shared): `merging_all_pairs_up_every_unit_of_the_kind_and_leaves_the_odd_one` (a unit away and another branch take no part; seven leave an odd one; a refusal changes nothing)
- [x] Test (server): `merging_all_turns_sixteen_grunts_into_eight_riflemen`
- [x] Client: a drop on an identical unit sends `MergeAll`
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 215 tests, 2026-12-25
- [x] App: browser client on a throwaway database, 2026-12-25 — one Grunt dragged onto its neighbour on a new island: eight Riflemen stood where the newer of each pair had been. Not tried: an odd number, the desktop build, a finger drag
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25: "when player merge unit of same level and type, multi merge it, if not an even amount, remain the level that not have a couple." Mine, and interim: which units pair up (by age, the newer keeps its tile), and that the new units are not merged again in the same order. On a throwaway server, 2026-12-28, an odd number leaves one: five Riflemen became two Grenadiers and a Rifleman in the browser, three Grenadiers a Machine Gunner and a Grenadier on the desktop with the released 0.1.14. **Not tried by hand:** a finger drag. A desktop client of 0.1.1 or older still sends the single `Merge`.

### FEAT-0028 · Fields on the world map fill up again
- **State:** Completed · **Spec:** docs/DESIGN.md §10 Marches · **Milestone:** M8
- [x] Config: `world.node_refresh_minutes` (15, `#[serde(default)]`, at most 10,080; 0 never refills)
- [x] Server: the populator's pass fills every gold, food and oil node that no march occupies to a new amount from its range, never less than it holds, once the interval has passed since the last refill (or since the server started)
- [x] Test (shared): `node_refresh_minutes` above a week is refused
- [x] Test (server): `fields_are_filled_up_again_every_fifteen_minutes` (not before the interval; a field in use and a gems field untouched; not again a minute later)
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 213 tests, 2026-12-25
- [x] App: none — server only
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "Please refresh oil, food and gold spot in interval time such as 15 minutes or any value that you think is balance." 15 minutes kept (ADR-046): a march takes 17 to 50 minutes to empty a field at 4 a second, so what limits a player is their march slots, not the fields near them. The time of the last refill is kept in memory, so a restart (every deploy) puts the next one a full interval away. Not seen on a running map.

### CR-0015 · Oil is level with food
- **State:** In-Progress · **Spec:** docs/DESIGN.md §7, §10 · **Milestone:** M8
- [x] Config: oil fields 400 (was 300), holding 4,000–12,000 (was 3,000–8,000) at 14,400 an hour (was 9,600); loot pays 10–15% of a force's training cost in oil (was 5–10%); `BALANCE` 2, so a server with a stored config takes the new defaults
- [x] Test (shared): `default_loot_follows_what_the_force_costs_to_train` expects 20–30 oil from the first camp
- [x] Test (server): the fog test expects 2,260 objects on a new map; the M5 bot, five runs: 3.5–4.1 simulated hours
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 213 tests, 2026-12-25
- [x] App: none — numbers only
- [ ] The live server after the deploy: the owner sees more oil fields on the map (the populator adds the missing hundred within a minute; fields already there keep what they hold until the first refill)
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "why is oil spot not balance with food spot? There is a shortage of oil." I had kept oil's old, lower ratio in CR-0012 because oil piled up in the M5 bot (4,450 at hour four); that bot trains almost no navy or air, which is where oil goes, so it was the wrong witness. With these numbers the bot holds about 8,000 oil at hour three: for an army-only island oil is now plentiful (ADR-046).

### BUG-0009 · The side pane ran off the screen with many orders in training
- **State:** Completed · **Milestone:** M8
- [x] The island's side pane scrolls once it is taller than the screen (`session_ui` in `main.rs`)
- [ ] Test: none — the pane's layout has no test; the browser check is the check
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 212 tests, 2026-12-25
- [x] App: browser client on a throwaway database, in a window 460 high — the pane ended above the window's edge with a scroll bar, and the wheel over it reached Build, Wounded and Sign out while the map stayed as it was — 2026-12-25
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-25: "please make the side panel scrollable, i didn't see other section when training multiple army, navy and air force." Each order adds a line to the Training section (CR-0009), which pushed Build, Reserve, Wounded and Sign out below the window's edge. The Test box stays open: nothing tests the pane's layout. Tried with army orders and five wounded in a short window, not with navy and air orders; not tried: the desktop build, a touch drag on the pane.

### CR-0014 · A unit in training keeps its tile
- **State:** Completed · **Spec:** docs/DESIGN.md §4 Training · **Milestone:** M8
- [x] State: `Training::tile` (`#[serde(default)]`); `training_at`; `tile_free` and `area_free` count it as taken
- [x] Rule: an order keeps the free tile nearest its building; the finished unit stands on it; an order on a full island keeps none and lands as before; the HQ growing the island moves kept tiles with everything else
- [x] Test (shared): `a_trained_unit_stands_by_its_building_or_waits_in_the_reserve_when_the_island_is_full` (kept tiles differ, refuse a unit and a building, and are where the units appear) · `a_kept_training_tile_moves_with_the_island_when_the_hq_grows_it`
- [x] Client: the kept tile is drawn in the branch's colour, faded, with the time left; the pointer over it names the unit
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 212 tests, 2026-12-25
- [x] App: browser client on a throwaway database — two Grunts ordered: two tiles by the Barracks counted down (0:44 and 1:44), the pointer over one read "Grunt (Lv 1) in training: ready in 0:37", and the Grunt stood on that tile when it reached zero — 2026-12-25
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-25: "when training unit, please occupy space first with indicator it is on training." Every order keeps a tile, also one waiting its turn; a kept tile cannot be moved (ADR-045, interim). The orders were sent through the API, not the Barracks panel. Not tried by hand: an order on a full island, a drag onto a kept tile, the desktop build.

### CR-0008 · Building and upgrading take no time
- **State:** Completed · **Spec:** docs/DESIGN.md §4 · **Milestone:** M8
- [x] Rule: a build, an upgrade and an upgrade to the limit are done in the command that pays for them; the HQ grows the island and the Mint starts paying at once
- [x] Work an island was stored with still finishes on its own time, and still refuses a second one meanwhile
- [x] Test (shared): `the_hq_costs_resources_and_grows_the_island_at_once` · `work_an_island_was_stored_with_still_finishes_on_its_time` · the upgrade, Mint and upgrade-to-the-limit tests expect the level at once
- [x] Test (server): `the_hq_is_built_at_once_and_grows_the_island`; the helper `built` no longer moves the clock
- [x] Client: the upgrade buttons show a price and no time
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 204 tests, 2026-12-24
- [x] App: browser client on a throwaway database — the HQ stood at level 1 the moment its tile was clicked and the island grew to 14×14; its upgrade button showed a price and no time, and one click made it level 2 with a 16×16 island
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-24: "every building, can you skip the timer? As long as player have the resource … Only remain the training timer and research timer." `buildings.specs[].base_seconds` and `BuildingsConfig::seconds` are no longer used by any rule; they stay in the config so stored configs load unchanged, and are M8's to remove or reuse (ADR-041). Healing still takes time: the owner named training and research, and healing was not asked about. Not tried by hand: an upgrade to the limit on a Barracks or the Mint, an island stored with work under way, the desktop build.

### CR-0009 · Research and training each have a section in the side pane
- **State:** Completed · **Spec:** docs/DESIGN.md §4 · **Milestone:** M8
- [x] Client: a "Research" section with what is under way and its countdown (or "Nothing under way") and the button that opens the research window; then "Training", then "Build"
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 204 tests, 2026-12-24
- [x] App: browser client on a throwaway database — the Research section read "Nothing under way", then "Army: 0:26" counting down, with "Open research" under it; Build came after it
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-24: "Make different section of it in the side info pane", read as: the two timers that remain each get their own section. Client only. Not tried by hand: the Training section next to it (unchanged), the desktop build.

### CR-0010 · A click on the map closes any open window
- **State:** Completed · **Milestone:** M8
- [x] Client: a click on the island closes the building, attack, research, battle and Reports windows; one on the world map closes the march and Reports windows; a click on a camp, a building or a map object opens that one
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 204 tests, 2026-12-24
- [x] App: browser client on a throwaway database — a click on an empty tile closed the research window, and another closed the HQ's panel; a click on the HQ opened its panel
- [x] Docs: CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-24. A click inside the side pane or inside a window closes nothing, so their own buttons keep working. Client only. Not tried by hand: the attack, battle and Reports windows, the world map, the desktop build.

### BUG-0008 · A refused recall kept the march locked for a moment
- **State:** Completed · **Milestone:** M8
- [x] `recall` gives up its transaction before it answers that nobody is on the march (`world.rs`)
- [x] Test (server): `a_march_whose_units_are_gone_ends_instead_of_stopping_the_loop` passes; it could not be made to fail here
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 204 tests, 2026-12-24
- [x] Docs: CHANGELOG · CHECKLIST · GOTCHAS
- **Notes:** Found by GitHub's run for `aab8cf6` on 2026-12-24: that test's march loop resolved 0 marches where it expected 1. The cause is inferred, not reproduced: the refused recall returned while its transaction still held the march's row lock (a dropped SQLx transaction rolls back a moment later), and the loop skips a locked march. In the game the loop would simply take it on its next pass.

### CR-0006 · A defeated camp is shown faded with its countdown
- **State:** Completed · **Spec:** docs/DESIGN.md §8 · **Milestone:** M8
- [x] Client: a beaten camp is drawn as a faded camp with the time until it is back, counting down; pointing at it says the same
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 202 tests, 2026-12-24
- [x] App: browser client on a throwaway database — a beaten camp stood faded on its tile showing 29:10, then 29:04 six seconds later
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST
- **Notes:** The owner on 2026-12-24, after asking what the dark square left by a beaten camp was. Client only; no rule changed. Not tried by hand: the text when pointing at the camp, the camp coming back at zero, the desktop build.

### CR-0007 · Marches on the world map are ten times faster
- **State:** In-Progress · **Spec:** docs/DESIGN.md §10 Marches · **Milestone:** M8
- [x] Config: default `world.march_speed` is 600 / 900 / 1,800 cells an hour for army / navy / air (was 60 / 90 / 180)
- [x] Test (shared): the march-speed tests expect the new defaults (600, 900, and 990 and 720 with bonuses)
- [x] Test (server): the world and raid tests keep one cell a minute through `TestApp::spawn_walking` and `walking_config`, the speed their timings were written for
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 202 tests, 2026-12-24
- [x] App: a throwaway server — a new server's config held 600 / 900 / 1,800, and a march of 6.3 cells was due in 38 s (6 min 20 s before); sent through the API, not seen moving on the map
- [ ] The live server: its stored config still holds the old speeds until `world.march_speed` is saved in the admin client
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The owner on 2026-12-24: "Reduce the time duration unit march in the world, its too long." No figure was given; ten times is mine and interim (ADR-040). A default only reaches a new server: a config already stored keeps its own numbers.

### BUG-0007 · A refused request could cost the caller its connection
- **State:** Completed · **Milestone:** M8
- [x] Test (server): `a_request_refused_before_its_body_arrived_leaves_the_connection_usable` — failed with the same error as CI (os error 10053) before the fix
- [x] The server takes in the whole body (2 MB at most) before anything answers (`read_body_first` in `lib.rs`)
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 203 tests, 2026-12-24
- [x] Docs: CHANGELOG · CHECKLIST · GOTCHAS
- **Notes:** Found by Forgejo run 25 (`3bc20d1`): `players_and_anonymous_callers_are_refused_on_every_admin_route` got a transport error where it expected 401. A handler refuses a caller who is not signed in, or not an admin, before it reads the body; when the answer went out before the body had arrived, the server closed the connection, and the next request the client sent on it failed. It depends on timing, so it had passed in every run before; the runner was busy that time. No screen to try: the test is the check.

### BUG-0006 · An empty page after a new build is deployed
- **State:** Completed · **Milestone:** M8
- [x] The server sends `Cache-Control: no-cache` with the page, its script and the game file, so a browser asks for the newest before using its copy
- [x] Test (server): `a_browser_is_told_to_ask_before_it_reuses_a_game_file`
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 196 tests, 2026-12-24
- [ ] App: the live site after the deploy — the script's answer carries `no-cache`: it does not (seen after the deploy of `305a1e9`: the page and the game file carry `no-cache`, the script still `max-age=14400` from Cloudflare, which also still served the old script from its own cache)
- [x] The page asks for the script under an address that carries the game file's date, so a kept script of an older build is never used (`web/index.html`); seen on a local server: `neowar-client.js?v=<date>` requested and the game started
- [x] App: the live site after the next deploy opens with no hard reload — after the deploy of `aab8cf6` (2026-12-24) the live page asked for `neowar-client.js?v=<the game file's date>` and drew the sign-in page in the Browser pane; not seen on the owner's machine
- [x] Docs: CHANGELOG · GOTCHAS
- **Notes:** Found by the owner on 2026-12-24 after the deploy of `7d1ddcf`: the sign-in page was empty. Not seen on the owner's machine by me; the cause is inferred. The server sent no caching header, and Cloudflare in front added `max-age=14400` to the script but not to the game file, so a browser that had played within four hours ran the old script against the new game file, which needs functions the old script does not have. A hard reload cures it. If Cloudflare's "Browser Cache TTL" overrides `no-cache`, that setting is the owner's to change. It does override it (2026-12-24), so the page now names the build in the script's address instead of relying on the header.

### FEAT-0025 · A Mint that makes gold every minute
- **State:** Completed · **Spec:** docs/DESIGN.md §2, §4 · **Milestone:** M8
- [x] Config: the `mint` building kind with its spec, and `buildings.mint_gold_per_minute` (5); a stored config without them reads the defaults
- [x] State: `minted_at`, the time up to which the Mint has paid (`#[serde(default)]`)
- [x] Rule: `settle` pays for every whole minute, at the level the Mint had during it; the next minute is a timer
- [x] Test (shared): `the_mint_pays_gold_for_each_whole_minute_and_each_level` · `a_config_stored_before_the_mint_existed_still_loads`
- [x] Test (server): `a_mint_built_before_logging_out_has_paid_at_the_next_login`
- [x] Client: the Mint in the build list, drawn as "M", with what it makes in its panel
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 200 tests, 2026-12-24
- [x] App: browser client on a throwaway database — a Mint on the island, and the gold rising — 2026-12-24
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** Asked for by the owner on 2026-12-24. The design had left production buildings out of version 1 (ADR-036). One Mint, no research, no storage cap. Balance, for M8: 5 gold a minute for each level is 7,200 a day at level 1 against 50 for a Grunt; the number was picked without play. Tried in the browser: the Mint drawn as "M", its panel saying "Makes 5 gold a minute", the gold up by 5 after a minute and by 20 a minute at level 4. The Mint was built through the API, not from the build list.

### FEAT-0026 · Raise a training building or the Mint several levels with one order
- **State:** Completed · **Spec:** docs/DESIGN.md §4 · **Milestone:** M8
- [x] Rule: `upgrade_max` raises a Barracks, Dock, Hangar or Mint as many levels as the HQ allows and the player can pay; the sum is paid at once and the times add up
- [x] State: `Building.rising`, how many levels it gains when done (`#[serde(default)]`)
- [x] Test (shared): `a_training_building_or_the_mint_goes_up_as_far_as_the_hq_and_the_purse_allow`, with each refusal
- [x] Test (server): the refusals reach the client, in `a_mint_built_before_logging_out_has_paid_at_the_next_login`
- [x] Client: a second button in the building's panel with the level it reaches, the price and the time, shown when that is more than one level
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 200 tests, 2026-12-24
- [x] App: browser client on a throwaway database — raise a Mint from level 1 to 4 with one click — 2026-12-24
- [x] Docs: DESIGN · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** Asked for by the owner on 2026-12-24 for "barrack, dock and airfield, mint"; asked which, the owner chose Barracks, Dock, Hangar and Mint, and one order for many levels (ADR-037). The levels all arrive together at the end. Tried in the browser with the HQ at level 4 and short building times: the button read "Upgrade to level 4" with the summed price and time, took 2,800 gold at once, and the Mint stood at level 4 when the time was up. The Build list said "to level 2" meanwhile; corrected after the try and not seen again. Not tried by hand: a Barracks, Dock or Hangar.

### FEAT-0027 · Desktop releases that update themselves
- **State:** Completed · **Milestone:** after M8 · **Source:** the owner, 2026-12-24 · **Decision:** ADR-042
- [x] Read how the sibling projects do it first (`hyper-stack`, `omni-toaster`, `flex-taskbar`): how a release is built and published on each forge, and how the app finds, downloads and applies an update
- [x] Settle before building: what the server does with a client older than it expects — the owner, 2026-12-25: refuse it and say update; also a release by version tag, and a check at start that installs only on a click
- [x] Shared and server: clients name their version; one older than `MIN_CLIENT` gets HTTP 426 `client_too_old` — server test
- [x] A build knows which forge it was published on (`NEOWAR_RELEASE_REPO`): one from GitHub asks GitHub, one from Forgejo asks Forgejo — unit test of both addresses
- [x] A settings screen in the game shows the version, checks for a newer one, and updates to it
- [x] Windows only for now; a download is checked against its published checksum before it replaces the game (the owner, 2026-12-24) — unit tests, and refused by hand with a wrong checksum
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 209 tests, 2026-12-25
- [x] App: desktop release build against a stand-in forge on this machine — the Settings button read "update 0.2.0" at start; with a wrong published checksum "Update" said the download does not match and the game's file was unchanged; with the right one the file was replaced by the download (same SHA-256), the new one started and the old one was removed — 2026-12-25
- [x] CI builds the desktop client as a release and publishes it on GitHub and on Forgejo — tag `v0.1.0` on `9a5752a`, 2026-12-25: Forgejo run 30 and GitHub's Release run both passed and published `neowar-client-windows-x64.exe` (71 MB) with `SHA256SUMS.txt`; each download matched its published checksum, and each file holds its own forge's address and `https://neowar.zacx.net`. `v0.1.1` (`2c70b73`) followed the same day the same way, so an update from 0.1.0 to 0.1.1 can now be tried from each forge. `v0.1.2` (`d3ffb3b`, 2026-12-25) the same way: Forgejo run 38 and GitHub's Release run passed, and each download matched its published checksum; it carries the side pane's scroll bar (BUG-0009) and the merge of every pair (CR-0016). `v0.1.3` (2026-12-25) carries the guest sandbox (FEAT-0009), the field fix (BUG-0010) and the hints at the pointer (CR-0017). `v0.1.4` (2026-12-25) carries the larger sign-in panel (CR-0019), the status bar (CR-0020) and the title case in research (CR-0021). `v0.1.5` (2026-12-25) carries drag to pan (CR-0022), the top boxes (CR-0023), the rail and status strip (CR-0024), Sign out in the bar (CR-0026) and God Mode (FEAT-0029). `v0.1.6` (2026-12-25) carries God Mode's XP, level and research (FEAT-0030), the toasts (CR-0027), Status closing on a click (CR-0028) and the wrapping top boxes (BUG-0012). `v0.1.7` (2026-12-26) carries the rail's icons (CR-0029), island windows closing on the world map (BUG-0014) and a lost connection as a toast (BUG-0015); both forges' downloads matched their checksums, and GitHub's 0.1.6 updated itself to 0.1.7 in the game on 2026-12-26, the file then matching 0.1.7's checksum. `v0.1.8` (2026-12-26) carries the balance for a month of play (CR-0030), camps above level 10 (CR-0031) and the recall fix (BUG-0016). `v0.1.9` (2026-12-26) carries Special Weapons (FEAT-0031), a pirate camp near every island (CR-0032) and the slower climb (CR-0033); GitHub's 0.1.8 updated itself to it in the game, the file then matching 0.1.9's checksum. `v0.1.10` (2026-12-26) carries the endless stronghold (FEAT-0032), the bonuses in the battle report (CR-0034) and the Research window's fix (BUG-0017); both forges' downloads matched their checksums, and Forgejo's 0.1.9 updated itself to it in the game on 2026-12-27, the file then matching Forgejo's 0.1.10 checksum. `v0.1.11` (2026-12-27) carries the art (FEAT-0033) and the click on the world map (BUG-0018); both forges' downloads matched their checksums, and GitHub's 0.1.10 updated itself to it in the game on 2026-12-27, the file then matching GitHub's 0.1.11 checksum. `v0.1.12` (2026-12-27) carries the art that moves (FEAT-0034); both forges' downloads matched their checksums, and Forgejo's 0.1.11 updated itself to it in the game the same day, the file then matching Forgejo's 0.1.12 checksum. `v0.1.13` (2026-12-27) carries the pictures in the windows (FEAT-0035); both forges' downloads matched their checksums, and GitHub's 0.1.12 updated itself to it in the game the same day, the file then matching GitHub's 0.1.13 checksum. `v0.1.14` (2026-12-28) carries the long price on a Heal button (BUG-0019), the backup that says when it failed (BUG-0020), the server that stops at once (CR-0035) and the smoke in front of the army and for pirates (CR-0036); both forges' downloads matched their checksums, and Forgejo's 0.1.13 updated itself to it in the game the same day, the file then matching Forgejo's 0.1.14 checksum
- [x] App: update an older real release to a newer one, once from each forge — 2026-12-25, on this Windows machine: the `v0.1.2` download from each forge showed "Settings · update 0.1.3", named its own forge as the source, downloaded, restarted itself as 0.1.3 ("This is the newest version"), left no `.old` file, and its file matched that forge's published 0.1.3 checksum
- [x] Docs: ARCHITECTURE · README · CHANGELOG · CHECKLIST · DECISIONS
- **Notes:** The two open boxes need two tags pushed by the owner (a first release, then a higher version). Not tried by hand: the `client_too_old` answer in the client (it shows the server's message like any refusal), a release talking to the live server over HTTPS, a virus scanner holding the new file, the Settings window on anything but Windows. The game is 71 MB, under the 100 MB the proxy in front of git.zacx.net lets through; the script stops at 95. The browser client needs none of this: it is always the server's build.

---

## Backlog

Not scheduled: work that would otherwise be forgotten.

### BUG-0022 · God Mode still says "Saved" after a refused save
- **State:** Completed · **Severity:** minor · **Milestone:** M8 · **Source:** trying FEAT-0029 on the desktop, 2026-12-28
- [x] A text that is not a config was refused in red with "Saved as version 2." from the save before still above it, and both lines stayed when the other tab was opened. A refusal now clears the old line, and changing the tab clears both
- [x] Test: none automatic, the window cannot be driven without a screen
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 245 tests, 2026-12-28
- [x] App: browser client on a throwaway server, 2026-12-28 — a good save, then a broken one: only the refusal is shown, and the other tab opens without it
- [x] Docs: CHANGELOG · CHECKLIST

### BUG-0021 · The bot that builds everything sometimes misses its day
- **State:** Completed · **Severity:** minor · **Milestone:** M8 · **Source:** the gate of CR-0036, 2026-12-27
- [x] Find why: `a_bot_reaches_every_building_and_researches_every_node` failed 2 of 13 runs. The same bot played on the rules alone, over 1,000 fixed seeds, missed 36: in the twelve looked at, every building stood and what was left at the end was at most the last special weapons nodes (2,000 gold each); upgrades and training spent the gold at every step, so their price was never saved. A player can save, so the game stays as it is
- [x] Fix the bot, not the day it is given: no upgrades and no further training while a new node could be started if only it were paid for
- [x] Found on the way: about 2 runs in 100 lost a fight that 32 previews had called safe, and the test wants every fight won. The bot now previews with twice the luck in the damage
- [x] Test: 12,000 runs on the rules alone without a miss or a lost fight; the test itself against the server twenty times, with pauses: 20 passed, 3.6 to 5.1 simulated hours — 2026-12-28
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 245 tests, 2026-12-28
- [x] App: none — a test only
- [x] Docs: CHECKLIST · GOTCHAS
- **Notes:** The first text here said both failures ended alike; the table had been read for only one of them. The replay on the rules alone was a throwaway and is not in the repository.

### BUG-0003 · The M5 exit bot passed or failed by luck
- **State:** Completed · **Milestone:** M5 · **Source:** the first GitHub CI run to reach the tests, 2026-12-23
- [x] The bot goes on until a unit of every branch is on the island, instead of asserting it after stopping
- [x] The bot trains a unit of any branch it has none of before spending on research, buildings and upgrades
- [x] Test: the bot test itself, run 20 times in a row — 20 passed, 3.2 to 11.7 simulated hours
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [x] App: none — a test only
- [x] Docs: CHECKLIST · README · GOTCHAS
- **Notes:** Two faults in the test, none in the game. It stopped as soon as every building and node was done and then asserted a unit of every branch was on the island; when a navy or air building finished last, none was yet. With that fixed, about one run in three never finished: the bot spent every coin on research, upgrades and army training, and never had gold left for a first navy or air unit. Before both fixes, 6 of 19 local runs failed. The M4 bot test may share the pattern of asserting on a random outcome; not examined.

### FEAT-0009 · Guest sandbox
- **State:** Completed · **Spec:** docs/ARCHITECTURE.md §7 · docs/DESIGN.md §13 · **Milestone:** M8
- [x] Settle the open points first — the owner on 2026-12-25: one shared sandbox, active computer players, 20 guests at once (ADR-047)
- [x] Config: `sandbox` (`guest_minutes` 15, `max_guests` 20, `npc_players` 8, `npc_reset_minutes` 60, `npc_raid_after_minutes` 5), `#[serde(default)]`, validated
- [x] A guest plays without an admin-made account, for exactly 15 minutes, then the game restarts and progress is lost — `POST /sandbox/api/auth/guest`; the session ends on the second, the account and its island are removed by the next pass, and the client starts a new game
- [x] Guests play in a world with computer players only; nothing they do touches the real world — a second schema reached through its own pool; guests cannot raid each other
- [x] Computer players: made by the server, play through game commands every 15 seconds, gather, raid a guest in sight after the guest's first five minutes, keep no shield, start again every hour
- [x] Test (shared): the sandbox section is validated
- [x] Test (server): `a_guest_plays_for_fifteen_minutes_and_then_starts_again` · `nothing_in_the_sandbox_reaches_the_real_world` · `the_sandbox_takes_a_limited_number_of_guests` · `a_guest_cannot_raid_another_guest` · `computer_players_play_by_themselves_and_start_again` · `a_computer_player_raids_a_guest_after_five_minutes`
- [x] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace — 221 tests, 2026-12-25
- [x] App: browser client on a throwaway database, 2026-12-25, with `guest_minutes` set to 2 — "Play as guest" gave an island and a countdown from 1:56; a merge and the sandbox's world map (pirates, a field) worked; at zero a new island of sixteen Grunts came with "Your guest time was up" and a new countdown. Eight computer players were on the map and had marches out. Not tried: a raid by a computer player on screen, a raid on one, the full sandbox message, the desktop build, the real 15 minutes
- [x] Docs: DESIGN · ARCHITECTURE · ROADMAP · README · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS
- **Notes:** Requested by the owner on 2026-12-22; built on 2026-12-25 when the owner picked it as the next item. Mine, and interim: a guest game is not kept across a page reload (a reload starts a new one, and the address must wait out its minute); a computer player sends one march at a time with its strongest units and never attacks pirates; one new guest per address per minute. Balance: in the test a computer player holds an HQ of level 2 within a minute of game time and level 3 after about half an hour, so a guest finds islands well ahead of their own. Tried on a throwaway server, 2026-12-28, the guest given an army and put beside a computer player: the guest raided it and won, it raided the empty island and took its share, and both stood in the guest's reports; the desktop build with the released 0.1.14 started a guest game and showed its map. With twenty stand-ins playing, the login screen says "The sandbox is full. Try again in a few minutes."
