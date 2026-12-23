# Changelog

What was done, one line per change that a player, an admin or someone running
the server would notice. Newest first. Nothing has been released yet, so
everything sits under **Unreleased**; when a version is released its lines
move under a heading with the version and date, and are not edited afterwards.

Each line starts with `Added`, `Changed`, `Fixed` or `Removed` and ends with
the ledger id from [TASKS.md](TASKS.md), or the milestone for work done before
the ledger existed (M0–M5).

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## Unreleased

### Project

- Added: a Forgejo CI workflow for the owner's Windows runner, running the whole gate (FEAT-0010)
- Fixed: CI on GitHub installs the Linux packages Bevy needs; its first run failed without them (FEAT-0010)
- Added: the work ledger (`docs/TASKS.md`), this changelog, the milestone checklist (`docs/CHECKLIST.md`) and the decision log (`docs/DECISIONS.md`)
- Added: a root `README.md` with screenshots, project rules for Claude in `.claude/`, and `docs/GOTCHAS.md`

### M5 — Tech tree and all branches

- Added: a tech tree of 18 nodes — nine unlock a building or pair of buildings, nine raise attack, hit points or training speed for one branch up to level 10 (M5)
- Changed: every building except the HQ needs its research first; the Camp and Barracks used to need only an HQ (M5)
- Added: the navy (Shipyard, Dock) and the air force (Airfield, Hangar), capped and trained the same way as the army (M5)
- Added: the Hospital and the Repair Center — each level holds 10 more wounded and heals 10% faster (M5)
- Added: the Tech Center, which limits how far upgrade research can go (M5)
- Added: the Special Force Center — convert an army unit into an elite one for gold, food, oil, gems and pearls (M5)
- Added: the Command Center and four heroes to hire; the leading hero's bonuses apply in fights and every hero's training bonus applies at base (M5)
- Added: the Communication Center can be built; it has no effect until the world map exists (M5)
- Added: battle reports record the bonuses both sides fought with, so a report still replays exactly (M5)
- Added: game client — the Research window, panels for the new buildings, training in the Dock and Hangar, a star on elite units (M5)

### M4 — HQ, buildings and training

- Added: buildings on the island — HQ, Camp and Barracks — with build, upgrade and move (M4)
- Added: the HQ level sets the island size, the force size and how high other buildings can go; the island grows when the HQ is upgraded (M4)
- Added: training units in a Barracks; a job started before logging out is finished at the next login (M4)
- Added: game client — the build menu, a panel per building, countdowns for construction and training (M4)

### M3 — Bandits, loot and config

- Added: six bandit camps on every island that return stronger after 30 minutes (M3)
- Added: fights with a seeded, replayable battle report; loot, XP and player levels (M3)
- Added: wounded units, healing for a share of the training cost, and the reserve (M3)
- Added: the admin can edit the whole game config while the server runs, with history and rollback (M3)
- Added: the admin can inspect a player's island and grant resources and items (M3)
- Added: game client — camps, the attack window with a force picker, the text battle report, wounded and reserve lists (M3)

### M2 — Island and merge

- Added: every player gets an island with 16 level-1 soldiers the first time they play (M2)
- Added: merging two identical units into one of the next level, and moving a unit, both decided by the server (M2)
- Added: a name for every level of every branch, from Grunt upwards (M2)
- Added: game client — the isometric island, drag and drop to merge or move, with valid targets highlighted (M2)

### M1 — Accounts and admin

- Added: accounts created by an admin; sign-in, sign-out and changing your own password (M1)
- Added: a new or reset password must be changed at first sign-in (M1)
- Added: a limit on failed sign-ins per username and per address (M1)
- Added: the admin client — list, create, disable, enable, reset password, set role (M1)
- Added: the game client runs in the browser as well as on the desktop (M1)
- Changed: an account has one session; signing in somewhere else signs the first client out (M1)

### M0 — Foundation

- Added: the Cargo workspace of five crates, the server with a health check against PostgreSQL, and a CI workflow (M0)
