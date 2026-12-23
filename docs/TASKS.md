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
Version : v0.0.2
Features : FEAT-0011
Bugs : BUG-0004
Change Request : CR-0003
```

---

## v0.0.1 — Planned

Milestone M6 — World map and PvE
([ROADMAP.md](ROADMAP.md#m6--world-map-and-pve)).

> **Exit:** a march sent before a server restart still arrives on time after
> it; a client never receives an object outside its visible area.

The split below follows the roadmap's bullets and `PLAN.md`'s outline row. The
steps are a first cut: `/milestone M6 start` refines them against
`docs/DESIGN.md` §10 and `docs/ARCHITECTURE.md` §5, §6 and §9 before any code
is written.

### FEAT-0001 · World tables, generation and island placement
- **State:** Pending · **Spec:** docs/DESIGN.md §10 (Layout), docs/ARCHITECTURE.md §4, §9 · **Milestone:** M6
- [ ] Config: world size and placement settings, validated
- [ ] Migration: `world_objects`; position (and the shield columns M7 needs) on `players`
- [ ] A new player's island is placed on a free spot of the 256×256 map; existing players are placed at first load
- [ ] Test: islands never overlap; placement is the same for the same seed; a full region is refused cleanly
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: none — server only
- [ ] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS

### FEAT-0002 · Populator: pirate camps and resource fields
- **State:** Pending · **Spec:** docs/DESIGN.md §10 · **Milestone:** M6
- **Depends on:** FEAT-0001
- [ ] Config: densities, levels and respawn of pirate camps and resource fields
- [ ] The populator keeps the world stocked as objects are beaten or emptied
- [ ] Test: with the test clock, a cleared area is restocked to its configured density and not beyond
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: none — server only
- [ ] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS

### FEAT-0003 · Visibility and server-side fog
- **State:** Pending · **Spec:** docs/DESIGN.md §10 (Fog of war), docs/ARCHITECTURE.md §9 · **Milestone:** M6
- **Depends on:** FEAT-0001
- [ ] A view radius from the Communication Center's level, in config (gives the building its effect, ADR-017)
- [ ] A world route that returns only objects inside the caller's visible area
- [ ] Test: **the exit check** — for many random worlds and positions, nothing outside the radius is ever returned, by any route or push
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: none — server only
- [ ] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS

### FEAT-0004 · Marches and the march loop
- **State:** Pending · **Spec:** docs/DESIGN.md §10 (Marches), docs/ARCHITECTURE.md §5 · **Milestone:** M6
- **Depends on:** FEAT-0001
- [ ] Migration: `marches`; march states as in ARCHITECTURE §5
- [ ] Commands to send and recall a march; units on a march cannot be merged, moved or picked again
- [ ] The march loop picks up due marches with `SKIP LOCKED` and resolves them (ADR-020)
- [ ] Test: **the exit check** — a march sent before a server restart arrives on time after it; two loops running at once resolve each march once
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: none — server only
- [ ] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS

### FEAT-0005 · Pirate camps, gathering and recall
- **State:** Pending · **Spec:** docs/DESIGN.md §10 (Marches), §6 · **Milestone:** M6
- **Depends on:** FEAT-0002, FEAT-0004
- [ ] A march that reaches a pirate camp fights it and carries the loot home; survivors and wounded as in island fights
- [ ] A march that reaches a resource field gathers until full or recalled, then returns
- [ ] Battle reports for world fights, replayable like island ones
- [ ] Test: loot arrives only when the march is home; a recalled gatherer brings what it had; a lost fight returns the wounded
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: none — server only
- [ ] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS

### FEAT-0006 · WebSocket push
- **State:** Pending · **Spec:** docs/ARCHITECTURE.md §6 (WebSocket) · **Milestone:** M6
- **Depends on:** FEAT-0003, FEAT-0004
- [ ] A WebSocket hub, authenticated with the session token; one connection per session
- [ ] Events for march progress, world changes in view, and `ConfigChanged`
- [ ] `neowar-net`: a WebSocket client for desktop and browser
- [ ] Test: an event reaches the players who can see it and nobody else; a replaced session's socket is closed
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: none — seen through FEAT-0007
- [ ] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS

### FEAT-0007 · Game client: the world view
- **State:** Pending · **Spec:** docs/DESIGN.md §10, docs/ARCHITECTURE.md §10 · **Milestone:** M6
- **Depends on:** FEAT-0003, FEAT-0005, FEAT-0006
- [ ] A world screen beside the island: fog, your island, pirate camps, resource fields, marches moving
- [ ] Send a march from a force picker; recall it; a list of marches with countdowns
- [ ] Test: projection and picking for the world view, as for the island
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: browser client on a throwaway database — open the world, march on a pirate camp, read the report, gather, recall
- [ ] Docs: DESIGN/ARCHITECTURE · README screenshot · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS

### FEAT-0008 · Heroes on marches, march speed research and march slots
- **State:** Pending · **Spec:** docs/DESIGN.md §4 (HQ defaults), §5, §9 · **Milestone:** M6
- **Depends on:** FEAT-0004
- [ ] A hero is assigned to a march or stays at base, replacing the single leader (ADR-016)
- [ ] The march-speed tech node the design lists (ADR-017)
- [ ] The HQ level limits how many marches are out at once
- [ ] Test: a hero cannot be on two marches; a state saved with a `leader` still loads
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: browser client on a throwaway database — send two marches with different heroes
- [ ] Docs: DESIGN/ARCHITECTURE · CHANGELOG · CHECKLIST · DECISIONS · GOTCHAS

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
- [ ] A Docker Compose file for PostgreSQL and the server (task 0.2, moved from M0)
- [x] A git remote: `origin` on Forgejo, with GitHub as a second push URL (the owner, 2026-12-23)
- [x] `.github/workflows/ci.yml` green on GitHub for a pushed commit (task 0.7) — `b56ff38`, 2026-12-23: fmt, clippy and 126 tests
- [x] A `.forgejo/workflows/ci.yml` that suits the Forgejo runner: manual checkout, PowerShell, no containers, the whole gate including the wasm clippy step
- [x] The owner sets the Forgejo repository secrets `NEOWAR_CI_PG_USER` and `NEOWAR_CI_PG_PASSWORD` (a PostgreSQL account on the runner with CREATEDB) — done 2026-12-23; run 5 passed the settings check
- [ ] The Forgejo workflow green for a pushed commit
- [ ] Add the wasm clippy step to the GitHub workflow too, so both run the whole gate
- [ ] Test: `docker compose up` gives a server that answers the health check
- [ ] Gate: fmt · clippy -D warnings · clippy wasm · test --workspace
- [ ] App: the browser client served by the composed server
- [ ] Docs: README · ARCHITECTURE §12 · CHANGELOG · CHECKLIST
- **Notes:** Docker is not installed on the development machine. The first CI run (2026-12-23, `bc66728`) failed on both forges. GitHub: `libudev-sys` could not find `libudev`; the workflow now installs Bevy's Linux packages, and that fix has not run yet. Forgejo: failed in 27 s and its log was not read; the sibling project's runner is a Windows machine without Node, published actions or containers, so the GitHub workflow (`ubuntu-latest`, `actions/checkout`, a PostgreSQL service) is unlikely to work there. Its own workflow (written 2026-12-23, not run yet) follows zenith-desklet's and assumes the same runner; the tests use the runner's PostgreSQL through two repository secrets. It builds into `C:\nw-ci`, which a Bevy debug build will fill with several gigabytes.
