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
| Git remote and a first CI run | Completed | Pushed to Forgejo and GitHub on 2026-12-23; CI green on both for `b740a24` |

## M0 — Foundation
> **Exit:** Workspace builds; CI is green; server answers a health check against PostgreSQL.
>
> **Met 2026-12-23.** The workspace builds and the health check is tested (2026-12-22). CI is green on both forges for `b740a24`: GitHub (fmt, clippy, 126 tests) and Forgejo run 6 (the whole gate, including clippy for the browser target). Getting there took four fixes: Linux packages for Bevy, a Forgejo workflow of its own, the M5 bot test (BUG-0003), and the test database cleanup.

| Item | State | Notes |
|---|---|---|
| Workspace and five crates | Completed | |
| Server settings, SQLx, migrations at startup | Completed | |
| Health check and the `Clock` trait | Completed | Tested with the test clock |
| Test harness: a database per test | Completed | Tests run in parallel |
| CI workflow | Completed | Green on both forges for `b740a24`. GitHub does not lint the browser target yet (FEAT-0010) |
| Docker Compose file | Completed | Built in M8 as `infra/docker-compose.yml` (FEAT-0010); development uses the local PostgreSQL |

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
| World tables, generation and island placement | Completed | FEAT-0001 · server only, tests |
| Populator: pirate camps and resource fields | Completed | FEAT-0002 · tests, and seen on a real server |
| Visibility and server-side fog | Completed | FEAT-0003 · the exit check passes for the route and the push |
| Marches and the march loop | Completed | FEAT-0004 · the restart exit check passes; the loop seen on a real server |
| Pirate camps, gathering, recall | Completed | FEAT-0005 |
| WebSocket push | Completed | FEAT-0006 · tests; seen in the browser (the report opened by itself) |
| Client: world view | Completed | FEAT-0007 · tried in the browser; the desktop build not tried |
| Heroes on marches, march speed research, march slots | Completed | FEAT-0008 · two marches with different heroes tried in the browser |

> **2026-12-23:** the server side is built and tested (gate green, 157 tests then). Both halves of the exit check pass as tests against the HTTP routes. A real server on a throwaway database was driven over HTTP: the map was stocked, the view was fogged, and a march fought a camp and came home. **No screen of M6 has been tried by hand**: no client shows the world yet.

> **Exit met 2026-12-23.** `a_march_sent_before_a_restart_arrives_on_time_after_it`: a march 300 seconds out does nothing at 299, fights at 300 and is home at 600, across a server restart and a new login. `a_player_is_never_sent_anything_outside_their_sight` and `an_event_reaches_the_players_who_can_see_it_and_nobody_else`: with four players on a fully stocked map, the view equals exactly what lies inside the sight, and a push reaches only those who can see the place and carries no data. Gate green, 163 tests. The world screen was tried in the browser on a throwaway database: open the map, march on a pirate camp with a hero, read the report, gather with another hero, recall, both home with their cargo. **Not tried by hand:** the desktop build of the world screen, a second player on the map, a lost fight, a gathering left to finish, and reconnecting after a dropped connection.

## M7 — PvP
> **Exit:** two bot players raid each other through a full cycle; every shield rule has a test.

| Item | State | Notes |
|---|---|---|
| Raid and shield rules | Completed | FEAT-0011 · rule tests |
| Raid marches on the server | Completed | FEAT-0012 · the exit check and the concurrency check pass |
| Reports for both sides, offline defence | Completed | FEAT-0013 · tested across a logout |
| Client: raids, shields, reports | Completed | FEAT-0014 · tried in the browser with two players; the desktop build not tried |

> **Exit met 2026-12-23.** `two_bots_raid_each_other_through_a_full_cycle`: two raids in 56 simulated hours; the first took 2000 gold, the second 400 back; gold, food and oil are conserved. Every shield rule is asserted there and in the rule tests: the peace shield, its end on time, its end on aggression, the post-defeat shield, its end on aggression, and no fight against an island shielded since the order. Two raids landing on one island at the same moment fight once. Gate green, 177 tests. Tried in the browser with two players: being raided, the shield, raiding back, both reports. **Not tried by hand:** the desktop build, the notice at a fresh login, a lost raid and a held defence on screen. The decisions the design left open are interim and were not put to the owner (ADR-027).

## M8 — Hardening and release
> **Exit:** a small group plays for a week without data loss or a blocking bug.

| Item | State | Notes |
|---|---|---|
| Islands from an older build are migrated | Completed | CR-0002 · rule and server tests |
| Login limit behind a reverse proxy | Completed | CR-0001 · tests; not tried behind a real proxy |
| Deployment: Docker Compose, TLS, the image | Completed | FEAT-0010 · live at `neowar.zacx.net` since 2026-12-23: Forgejo builds, publishes and deploys each push to `main`. **Not tried by hand:** the login limit behind Caddy, and the `backup` profile on the live server |
| Backup and restore drill | Completed | FEAT-0015 · a test backs a game up, restores it into a clean server and plays on. The drill with the production compose file, 2026-12-27: backed up, the database volume removed, restored with the same data, played on; also over a game with `replace`, and from cron. **Not checked:** the backups of the live server |
| The server stops at once when told to | Completed | CR-0035 · 2026-12-27 · 0.5 s in the composed stack with a player connected. **Not checked:** a deploy of the live server |
| A failed backup is never taken for a good one | Completed | BUG-0020 · 2026-12-27 · seen in the drill with a wrong password; an incomplete dump is refused by `restore.sh` |
| Client errors and reconnect | Completed | FEAT-0016 · server test; tried in the browser across a server restart; the desktop build not tried |
| Logging and metrics | Completed | FEAT-0017 · request and march log lines; server numbers on the admin client's Server tab. The Server tab was seen on a throwaway server, 2026-12-28. Not read: the production log |
| Balance pass with bots | Completed | FEAT-0018 · one change, measured and approved (buildings and research also cost food, ADR-031). The live server's stored config is not changed by it; the luck in drops, late oil and the cost of a lost defence are left for real play |
| Menu taps and grid lines | Completed | BUG-0001, BUG-0002. Not tried by hand: a real touch tap, and the desktop build |
| Drag a building to move it | Completed | FEAT-0019 · tried in the browser with scripted pointer events. Not tried by hand: a real mouse or finger, and the desktop build |
| Units walk to a bandit camp; march markers | Completed | FEAT-0020 · tried in the browser. Not seen: the walk back, another player's march, the desktop build |
| Training queue of five | Completed | FEAT-0021 · rule and server tests; tried in the browser |
| Units glide when moved or merged | Completed | FEAT-0022 · tried in the browser with scripted pointer events; not with a real mouse or finger |
| Tab on the sign-in screen; stay signed in | Completed | BUG-0005, FEAT-0023 · tried in the browser. Not tried: a remembered session that ended on the server meanwhile |
| Dock for island and world | Completed | FEAT-0024 · tried in the browser |
| Trained units take a tile | Completed | CR-0003 · rule and server tests; tried in the browser. Not tried by hand: a full island |
| Empty page after a deploy | Completed | BUG-0006 · server test; the header seen on a local server. The header did not survive Cloudflare for the script; the page now asks for the script by the game file's date. Seen working on the live site after the deploy of `aab8cf6`, 2026-12-24 |
| The Mint | Completed | FEAT-0025 · rule and server tests; tried in the browser |
| Upgrade several levels with one order | Completed | FEAT-0026 · rule and server tests; tried in the browser on a Mint, not on a training building |
| A training queue per building | Completed | CR-0004 · 2026-12-24 · tried in the browser with two Barracks. Not tried by hand: Dock, Hangar, a building above level 1 |
| Desktop releases that update themselves | Completed | FEAT-0027 · 2026-12-25 · updated by hand from a stand-in forge on this machine, wrong checksum refused. `v0.1.0` published by both forges' workflows, downloads match their checksums; `v0.1.1` to `v0.1.14` likewise. On 2026-12-25 the released 0.1.5 from GitHub updated itself to 0.1.6 (the file then matched GitHub's 0.1.6 checksum, no `.old` left) and signed in to a throwaway server. On 2026-12-26 the released 0.1.5 from Forgejo did the same: its Settings named `https://git.zacx.net/owner/neo-war`, it restarted as 0.1.6, and the file matched Forgejo's 0.1.6 checksum. The `v0.1.2` release from each forge updated itself to `v0.1.3` in the game, 2026-12-25; GitHub's `v0.1.6` to `v0.1.7` on 2026-12-26 and `v0.1.10` to `v0.1.11` on 2026-12-27; Forgejo's `v0.1.11` to `v0.1.12` and GitHub's `v0.1.12` to `v0.1.13` on 2026-12-27; Forgejo's `v0.1.13` to `v0.1.14` on 2026-12-28. **Not done:** signing in with a released game |
| Building takes no time | Completed | CR-0008 · 2026-12-24 · tried in the browser: HQ built and upgraded at once. Not tried by hand: upgrade to the limit |
| Research and training sections | Completed | CR-0009 · 2026-12-24 · seen in the browser |
| A map click closes windows | Completed | CR-0010 · 2026-12-24 · research and building windows tried. Not tried by hand: attack, battle, Reports, the world map |
| A refused recall lets go of its march | Completed | BUG-0008 · 2026-12-24 · cause inferred, not reproduced |
| A refusal keeps the connection | Completed | BUG-0007 · 2026-12-24 · server test |
| A defeated camp faded with its countdown | Completed | CR-0006 · 2026-12-24 · seen counting down in the browser |
| Faster marches | In-Progress | CR-0007 · 2026-12-24 · 6.3 cells in 38 s on a new server. Open: the live server's stored config still has the old speeds |
| The Mint pays by the second | Completed | CR-0011 · 2026-12-25 · rule and server tests; the gold seen counting up in the browser |
| Balance by level, second pass | Completed | CR-0012 · 2026-12-25 · M5 bot 2.9–4.0 h in eight runs. Measured by the island bots only; not played; the world map's numbers measured by nothing |
| A new balance reaches a stored config | In-Progress | CR-0013 · 2026-12-25 · server test. Open: seen on the live server |
| A unit in training keeps its tile | Completed | CR-0014 · 2026-12-25 · rule tests; seen in the browser counting down and filled. Not tried by hand: a full island, a drag onto a kept tile |
| The side pane scrolls | Completed | BUG-0009 · 2026-12-25 · seen in the browser in a short window. No test; not tried: the desktop build, a touch drag |
| One merge merges every pair | Completed | CR-0016 · 2026-12-25 · rule and server tests; sixteen Grunts to eight Riflemen in the browser. An odd number leaves one, in the browser and on the desktop, 2026-12-28. Not tried by hand: touch |
| Fields fill up again | Completed | FEAT-0028 · 2026-12-25 · server test. Not seen on a running map |
| Oil level with food | In-Progress | CR-0015 · 2026-12-25 · numbers; M5 bot 3.5–4.1 h in five runs. Open: seen on the live server |
| Every victory gives some of everything | Completed | CR-0025 · 2026-12-25 · shared tests, the gate, two fights through the API of a running server. Not tried: a pirate fight by hand |
| Sign out in the status bar | Completed | CR-0026 · 2026-12-25 · seen and used in the browser. Not seen on the desktop |
| God Mode: XP, level, research, fill to the maximum | Completed | FEAT-0030 · 2026-12-25 · server test; filled to the maximum and seen on the island in the browser. On the desktop with the released 0.1.14, 2026-12-28: level and one research of another player typed by hand and set |
| God Mode for admins | Completed | FEAT-0029 · 2026-12-25 · server test; button, player list, loaded amounts, a set and a settings save seen in the browser. On the desktop with the released 0.1.14, 2026-12-28: gold and a setting typed by hand, a broken setting refused, no button for a player. BUG-0022 came out of it |
| Dragging the ground moves the view | Completed | CR-0022 · 2026-12-25 · seen on the desktop, island and world map. Not tried with a finger |
| Level and resources along the top | Completed | CR-0023 · 2026-12-25 · seen on the desktop. Not seen wrapping on a narrow screen |
| Art for units, buildings and the maps | Completed | FEAT-0033 · 2026-12-27 · two client tests; seen in the browser: every building and unit look, wounded, in training, away on a march, a beaten camp, a drag and merge, zoomed in and out, the world map with a march. On the desktop with the released 0.1.11, on a throwaway server, 2026-12-27: the same island with a real mouse, a merge and zoom, and on the world map another player's island and march, a gem and a pearl field, an emptied field, and a march of our own. |
| Pictures in the windows | Completed | FEAT-0035 · 2026-12-27 · one client test. In the browser on a throwaway server, 2026-12-27: Status with units in training, buildings to build and wounded; the Camp, Barracks and Special Force Center windows; a bandit camp, the stronghold and a pirate camp with the units to send; the list of reports and a battle report with its hints. On the desktop with the released 0.1.13, 2026-12-27, with a real mouse: Status with a unit in reserve, a raid in the list of reports and its report, the Barracks, a bandit camp, and another player's island with its list scrolled by the wheel. **Not tried by hand:** a building under construction |
| Smoke in front of the army, and for pirates | Completed | CR-0036 · 2026-12-27 · one client test. In the browser on a throwaway server, frame by frame: 27 units on a bandit camp, and a pirate camp beaten on the world map. On the desktop with the released 0.1.14, on a throwaway server, 2026-12-28, frame by frame: the same two. Pirates beaten by another player, in the browser, 2026-12-28 |
| The pages for the week of play | Completed | FEAT-0036 · 2026-12-28 · the players' first steps followed in the browser on a throwaway server. The owner's page was not tried on the Mac or from a second network |
| The admin client shows Create and its refusals | Completed | BUG-0023 · 2026-12-28 · seen in the admin client on a throwaway server. Not tried: making an account with a password, sending a password reset, and Grant |
| New islands near existing ones | Completed | CR-0037 · 2026-12-28 · one shared and one server test; five new players in the browser on a throwaway server |
| God Mode shows only the refusal | Completed | BUG-0022 · 2026-12-28 · seen in the browser on a throwaway server. The desktop build with the fix was not tried |
| The M5 bot no longer misses its day by luck | Completed | BUG-0021 · 2026-12-28 · 20 of 20 runs, 3.6 to 5.1 simulated hours. A test only |
| Art that moves | Completed | FEAT-0034 · 2026-12-27 · three client tests. In the browser on a throwaway server, 2026-12-27, recorded frame by frame: a tank and a carrier dragged in the four directions; three pairs merged at once, each with its flash; the walk to a bandit camp from behind, the smoke, and the walk back from the front; rotors, flags and waves; three marches gathering and coming home, each facing its way. On the desktop with the released 0.1.12, 2026-12-27, with a real mouse: a tank turned while dragged, the walk to a camp from behind and its smoke, the flash of a merge, and a march up the world map from behind. |
| A long price on a Heal button is whole | Completed | BUG-0019 · 2026-12-27 · seen in the browser with long and short prices, and on the desktop with the released 0.1.14, 2026-12-28 |
| A world map click closes every window | Completed | BUG-0018 · 2026-12-27 · seen in the browser with a report and with Research |
| An endless stronghold | Completed | FEAT-0032 · 2026-12-26 · the month bot, two runs: everything on day 28 and 30, as before; it opens on day 22, ten or eleven stages by day 28, eleven or twelve at the end. In the browser stage 1 was won and stage 2 lost; on the desktop with 0.1.10 a full force of 28 won stages 1 to 10 and lost stage 11 |
| Bonuses in the battle report | Completed | CR-0034 · 2026-12-26 · seen in the browser: "army +26% attack, +15% hit points". On the desktop with 0.1.11 the defender of a raid saw their own bonuses too. A hero's bonus, in the browser, 2026-12-28 |
| Research window clear of the side rail | Completed | BUG-0017 · 2026-12-26 · seen in the browser at 1,024 wide with the longest price; under about 1,000 it would still overlap |
| Special weapons for gems and pearls | Completed | FEAT-0031 · 2026-12-26 · the month bot, four runs: under 120 gems or pearls in hand up to day 18; HQ 10 on day 21–23, everything on day 29–30. Bought in the browser and on the desktop with 0.1.9, on a throwaway server. The fight after it showed no figure for the bonus; the shared tests hold that |
| The XP table after pirates near home | Completed | CR-0033 · 2026-12-26 · the month bot, four runs: HQ 10 on day 20, 20, 21, 23; everything on day 26–28. Numbers only; nothing to try by hand |
| A pirate camp near every island | Completed | CR-0032 · 2026-12-26 · the month bot, six runs: 131–187 camps beaten by day 24 where chance gave 64–135; HQ 10 on day 15–19, everything on day 25–27. On a throwaway server a new player with only a level 4 camp in sight had a level 1 camp too after the next start. On the desktop with 0.1.9, on a throwaway server: such a camp was attacked and beaten and its loot came home. **Not tried by hand:** the hour passing on a real clock |
| Camps above level 10 | Completed | CR-0031 · 2026-12-26 · the month bot, three runs: about 13 safe wins a day mid-game instead of 18; HQ 10 on day 19–21, everything on day 26–27. On the desktop with 0.1.9, on a throwaway server: a level 12 camp was fought and beaten by a far stronger force. **Not tried by hand:** an even fight |
| Balance for a month of steady play | Completed | CR-0030 · 2026-12-26 · the month bot, three runs on the new numbers: HQ 10 on day 18–24, everything on day 26–36. **Not checked:** with real players; the late game has little to fight |
| A recall refused as returning lets go of its march | Completed | BUG-0016 · 2026-12-26 · found by Forgejo's run 61; cause inferred from BUG-0008, not reproduced |
| A lost connection as a toast | Completed | BUG-0015 · 2026-12-26 · seen on the desktop: shown with the server stopped, gone when it was back; seen again in the released 0.1.7. Not seen in the browser |
| Island windows close on the world map | Completed | BUG-0014 · 2026-12-26 · a camp's window seen on the desktop, the HQ's window with the released 0.1.7. Not tried: the browser |
| Icons on the rail | Completed | CR-0029 · 2026-12-25 · seen on the desktop. Not seen in the browser |
| Toasts at the bottom right | Completed | CR-0027 · 2026-12-25 · rising, stacking and the place seen in the browser. Three at once seen on the desktop on 2026-12-26; the cap of five, the leaving and a warning are tests. A warning toast seen on the desktop on 2026-12-26 (BUG-0015). **Not seen by eye:** the leaving to the right |
| A click on the ground closes Status | Completed | CR-0028 · 2026-12-25 · seen on the island in the browser. Not seen on the world map or the desktop |
| Top boxes wrap | Completed | BUG-0012 · 2026-12-25 · seen in the browser |
| Rail and status strip (the strip replaced by toasts, CR-0027) | Completed | CR-0024 · 2026-12-25 · rail, hover, click and "Research completed" seen on the desktop. **Not seen:** the strip's lines for training, battles, marches and refusals |
| Title case in the research status | Completed | CR-0021 · 2026-12-25 · seen in the Research window ("Done", "Level 0 of 10") |
| Status bar with Settings and the update notice | Completed | CR-0020 · 2026-12-25 · seen on the desktop sign-in screen. **Not seen:** the update notice in it, the dock above it on the island |
| A larger sign-in panel | Completed | CR-0019 · 2026-12-25 · seen in the desktop client. Not seen in the browser or on the change-password screen |
| Fields in sight of every island | Completed | BUG-0011 · 2026-12-25 · shared and server tests; seen in the database of a running server. Not seen on screen or on the live server |
| A restart refreshes the map | Completed | CR-0018 · 2026-12-25 · server test; seen in the database across a restart |
| Emptied fields stay and refill | Completed | BUG-0010 · 2026-12-25 · server tests; an emptied field seen faded and then refilled in the browser. Not tried: on the live server |
| Hints at the pointer | Completed | CR-0017 · 2026-12-25 · no test; seen in the browser on the island and the world map. Not tried: desktop |
| Guest sandbox | Completed | FEAT-0009 · 2026-12-25 · six server tests: the fifteen minutes to the second, nothing reaches the real world, the limits, no guest raids a guest, computer players grow, raid and start again; played in the browser through a restart. A raid either way on screen in the browser, and a guest game on the desktop with the released 0.1.14, 2026-12-28; the message of a full sandbox too |
| Wounded units keep their tiles | Completed | CR-0005 · 2026-12-24 · tried in the browser: stay, cannot be dragged, block the tile, heal in place. Not tried by hand: navy and air |
