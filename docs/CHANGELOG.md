# Changelog

What was done, one line per change that a player, an admin or someone running
the server would notice. Newest first. A change waits under **Unreleased**;
when a version is released its lines move under a heading with the version
and date, and are not edited afterwards.

Each line starts with `Added`, `Changed`, `Fixed` or `Removed` and ends with
the ledger id from [TASKS.md](TASKS.md), or the milestone for work done before
the ledger existed (M0–M5).

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## Unreleased

- Fixed: the admin client shows its Create button without widening the window, and the reason a save was refused stands at the top where it is seen (BUG-0023)
- Added: a page for players and one for the owner, for the week of play that finishes M8 (FEAT-0036)
- Changed: a new island lies within 16 cells of another one, so that players find each other; islands that exist stay where they are (CR-0037)
- Fixed: God Mode no longer shows "Saved" beside the reason a save was refused, nor keeps a message when the tab is changed (BUG-0022)

## 0.1.14 — 2026-12-28

- Changed: the smoke of a beaten bandit camp is seen in front of the army, and pirates beaten on the world map go up in smoke too (CR-0036)
- Changed: the server stops at once when told to, after answering the requests it has, so a deploy no longer waits for Docker to kill it (CR-0035)
- Fixed: a daily backup that fails says so, keeps no empty dump and deletes no older one; a restore refuses a dump that is not complete before it touches the game (BUG-0020)
- Fixed: a Heal button with a long price is no longer cut at the edge of the Status panel; it goes under the unit's name (BUG-0019)

## 0.1.13 — 2026-12-27

- Added: units, buildings and camps are shown with their picture in the windows: building, training, reserve and wounded, the units to send, conversion, the enemy's force and the reports (FEAT-0035)
- Changed: a round in a battle report gives picture, count and level of each unit; the name is shown when the pointer is on it (FEAT-0035)
- Changed: the units to send on a march scroll, so that the button below them stays on the screen (FEAT-0035)

## 0.1.12 — 2026-12-27

- Added: the art moves. Units face the way they are dragged, walk or march; rotors turn, flags wave, ships rise and fall, the camp fire flickers; units that merge flash and a fallen bandit camp goes up in smoke (FEAT-0034)

## 0.1.11 — 2026-12-27

- Added: art. Units, buildings, bandit camps and everything on the world map are small models instead of coloured squares, on a green island in the sea; a unit's look changes six or seven times on its way to level 20 (FEAT-0033)
- Fixed: a click on the ground of the world map closes a battle report and the Research window too, as on the island (BUG-0018)

## 0.1.10 — 2026-12-26

- Added: a bandit stronghold from player level 20 that is a tenth stronger after every defeat, without end, and pays 10 gems and 10 pearls for each stage (FEAT-0032)
- Added: a battle report names what your research and hero added to the attack and hit points of the units that fought (CR-0034)
- Fixed: the Research window no longer slides under the side rail in a window 1,024 wide (BUG-0017)

## 0.1.9 — 2026-12-26

- Added: Special Weapons for the army, navy and air force, three researches paid in gems and pearls that add up to 20% attack (FEAT-0031)
- Changed: the player levels 16 to 20 need more XP, level 20 now 70,000 instead of 58,000, so HQ 10 again comes after about three weeks (CR-0033)
- Added: once an hour every island gets a pirate camp in sight that its owner can take on, where none is left, so pirates no longer run out near home (CR-0032)

## 0.1.8 — 2026-12-26

- Added: bandit camps of level 11 to 20 and pirate camps of level 11 to 14, a match for a player of their level; their loot rises by a fifth a level; level 20 now needs 58,000 XP (CR-0031)
- Changed: the player levels above 4 need more XP, level 20 now 50,000 instead of 22,000, so the climb to HQ 10 takes about three weeks of steady play instead of ten days; a hero costs 25 gems instead of 3 (CR-0030)
- Fixed: a recall refused because the march is already on its way home no longer holds the march for a moment, which made a server test fail now and then (BUG-0016)

## 0.1.7 — 2026-12-26

- Fixed: a lost connection is said by a warning toast at the bottom right, not only by a line in the Status panel (BUG-0015)
- Fixed: a bandit camp's or a building's window no longer stays open on the world map (BUG-0014)
- Tests: the toast stack is drawn with no window to check its cap of five, a toast leaving to the right and a warning staying while it is true (CR-0027)
- Added: icons on the rail: a house for Status, a microscope for Research, an envelope for Reports (CR-0029)
- Fixed: the M5 bot test no longer fails by chance; the bot checks a fight under many seeds before taking it (BUG-0013)

## 0.1.6 — 2026-12-25

- Changed: notices are toasts at the bottom right that rise from below, stack with the newest on top and leave to the right, moved by springs; the strip above the dock is gone (CR-0027)
- Changed: a click on the ground closes the Status panel like the other panels (CR-0028)
- Fixed: the level and resource boxes along the top wrap onto a second row when they do not fit, instead of running off the screen (BUG-0012)
- Added: God Mode sets a player's XP, level and every research level, and fills a player to the maximum of everything in one click (FEAT-0030)

## 0.1.5 — 2026-12-25

- Added: God Mode for admins, from a button in the status bar: set any player's resources to exact amounts and edit the game settings without leaving the game (FEAT-0029)
- Changed: every won fight against bandits or pirates gives gold, food, oil, build tools, tech crates, gems and pearls; the rarer the thing, the less of it (CR-0025)
- Changed: Sign out is a button in the status bar, beside Settings; the browser has the bar too (CR-0026)
- Changed: dragging the open ground moves the view, on the island and on the world map (CR-0022)
- Changed: the level, XP and every resource are shown in boxes along the top of the screen (CR-0023)
- Changed: a rail on the left opens Status, Research and Reports by hovering or clicking, and a strip above the dock says what just finished (CR-0024)

## 0.1.4 — 2026-12-25

- Changed: the research status reads "Done" and "Level 1 of 10" (CR-0021)
- Changed: the desktop client has a status bar along the bottom with the version, a larger Settings button with an icon, and the update notice; the update form in Settings has its own background and larger text and buttons (CR-0020)
- Changed: the sign-in panel is larger: wider, with bigger text, fields and buttons (CR-0019)
- Checked: the released 0.1.2 game updates itself to 0.1.3 from Settings, from Forgejo and from GitHub (FEAT-0027)
- Fixed: every island has at least two gold, two food and two oil fields in sight; before, about three islands in ten saw none of a given kind (BUG-0011)
- Changed: when the server starts, every gold, food and oil field is full and every beaten bandit camp is back (CR-0018)

## 0.1.3 — 2026-12-25

- Fixed: a gold, food or oil field gathered to nothing stays on the map, faded, and is full again at the next refill, instead of vanishing and reappearing somewhere far away; oil fields are violet, where they were a grey hard to see on the map, and every field shows the first letter of what it gives (BUG-0010)
- Changed: what is under the pointer is named in a hint beside it, on the island and on the world map; a building's hint says what it does (CR-0017)
- Added: "Play as guest" on the sign-in screen: a visitor without an account plays for 15 minutes in a sandbox world of its own, against computer players that build, gather and raid; then the game starts again from nothing. At most 20 guests at once (FEAT-0009)

## 0.1.2 — 2026-12-25

- Changed: merging two units also merges every other pair of the same units on the island; an odd one is left as it was (CR-0016)
- Added: every 15 minutes the gold, food and oil fields on the world map that nobody is gathering from are full again (`world.node_refresh_minutes`) (FEAT-0028)
- Changed: oil is level with food by default: as many oil fields, as rich and as fast, and loot pays 10–15% of a force's cost in oil instead of 5–10%; the new numbers replace the live server's config at the deploy (CR-0015)
- Fixed: the island's side pane scrolls when it is taller than the screen, so the sections under a long Training list can be reached (BUG-0009)

## 0.1.1 — 2026-12-25

The version number only, to give a 0.1.0 client an update to find (FEAT-0027).

## 0.1.0 — 2026-12-25

The first desktop release: everything built up to it.

### Desktop releases

- Added: a tag `v<version>` builds the Windows game client on Forgejo and on GitHub and publishes it with its checksum (FEAT-0027)
- Added: a Settings window in the desktop client with its version; it looks for a newer release at start, on the forge it was downloaded from, and on a click downloads it, checks it against the published checksum, replaces itself and restarts (FEAT-0027)
- Added: clients name their version to the server, which tells one that is too old to update instead of letting it play (FEAT-0027)
- Changed: a released desktop client starts with the public server's address in its sign-in screen and opens no console window (FEAT-0027)

### Project

- Added: a Forgejo CI workflow for the owner's Windows runner, running the whole gate (FEAT-0010)
- Fixed: CI on GitHub installs the Linux packages Bevy needs; its first run failed without them (FEAT-0010)
- Added: the work ledger (`docs/TASKS.md`), this changelog, the milestone checklist (`docs/CHECKLIST.md`) and the decision log (`docs/DECISIONS.md`)
- Added: a root `README.md` with screenshots, project rules for Claude in `.claude/`, and `docs/GOTCHAS.md`

### M8 — Hardening and release

- Changed: an island saved by an older build is brought forward with everything on it, instead of being replaced by a new one (CR-0002)
- Changed: behind a reverse proxy named in `NEOWAR_TRUSTED_PROXY`, the login limit counts each player's own address, not the proxy's (CR-0001)
- Added: the game says when it cannot reach the server, keeps trying, and fetches the island and the map again when it is back (FEAT-0016)
- Added: a `Dockerfile` for the server with the browser client inside, and `infra/docker-compose.yml` with PostgreSQL and a daily backup, in the layout of the owner's other self-hosted projects (FEAT-0010)
- Changed: the Forgejo `docker` job builds the image even without the registry secrets (pushing only with them), and the `deploy` job runs only when the repository variable `NW_DEPLOY` is `true`; the README has the Caddy site entry for `neowar.zacx.net` (FEAT-0010)
- Fixed: the first deploy (Forgejo run 12) created the production PostgreSQL with the test database settings, because the workflow set them for every job; they are now on the `check` job only, and a failed health check prints the server's last lines (FEAT-0010)
- Added: `infra/scripts/restore.sh`, which restores a backup into an empty database (or over the present one when told to `replace` it), and a server test that backs a game up, restores it into a clean server and plays on (FEAT-0015)
- Fixed: nothing could be pasted into a text field in the browser, because the window cancelled the browser's own handling of Ctrl+V (BUG-0004)
- Changed: in the default config, buildings and research also cost food, half as much as gold, so food no longer piles up unused; a server that already has a stored config keeps it (FEAT-0018)
- Changed: building and upgrading take no time; only training and research do (CR-0008)
- Changed: research and training each have their own section in the side pane (CR-0009)
- Changed: the Mint makes gold every second instead of every minute, a quarter of a coin for each level by default, and the gold shown counts up as it is made (CR-0011)
- Changed: default loot follows the level: a camp or a pirate fleet pays a share of what its force costs to train, pirates half as much again, and the chance of build tools, tech crates, gems and pearls rises with every level (CR-0012)
- Changed: by default a research upgrade level costs and takes 1.6 times the one before, not twice; fields on the world map hold twice as much and give it four times as fast, and a unit carries 400 a level (CR-0012)
- Changed: a build with a new balance puts its default numbers on a server that already stored a config, as a new version, so the faster marches and the rest reach the live game with the deploy (CR-0013)
- Changed: a unit in training keeps its tile from the order on, shown faded with the time it still needs (CR-0014)
- Changed: a click on the map closes any open window (CR-0010)
- Fixed: a refused recall held its march locked for a moment after answering, so the march loop could skip it; seen as a failed test on GitHub (BUG-0008)
- Changed: a defeated bandit camp is drawn faded with the time until it is back (CR-0006)
- Changed: marches on the world map are ten times faster by default: 600, 900 and 1,800 cells an hour (CR-0007)
- Changed: a wounded unit stays on its tile, where it can do nothing, and stands there again when healed instead of going to the reserve (CR-0005)
- Changed: each Barracks, Dock and Hangar has its own training queue of five, instead of one queue for the branch (CR-0004)
- Added: one order raises a Barracks, Dock, Hangar or Mint as many levels as the HQ allows and you can pay (FEAT-0026)
- Added: the Mint, a building that makes gold every minute, also while you are away (FEAT-0025)
- Fixed: a request refused before its body had arrived made the server close the connection, so the caller's next request failed; seen as a failed test in CI (BUG-0007)
- Fixed: after a new build was deployed the page could stay empty, because a browser kept the old script next to the new game file; the server now has browsers ask for the newest first, and the page asks for the script by the date of the game file, because Cloudflare kept the script all the same (BUG-0006)
- Changed: a trained unit appears on the island by its training building; it waits in the reserve only when no tile is free (CR-0003)
- Changed: the button to the world map and back is in a dock at the bottom of the screen (FEAT-0024)
- Added: "Stay signed in" on the browser's sign-in screen: the game opens on the island at the next visit, for as long as the session lasts (FEAT-0023)
- Fixed: in the browser, Tab in the username field left the game instead of going to the password field (BUG-0005)
- Added: up to five units of a branch can be ordered at a time; those beyond the training places wait their turn (FEAT-0021)
- Added: a unit slides onto the tile it is moved to or merged on (FEAT-0022)
- Added: units sent against a bandit camp walk to it and the survivors walk back; on the world map the player's own march shows its strongest unit's colour, its unit count and its direction (FEAT-0020)
- Added: a building is moved by dragging it, like a unit; a click still opens it (FEAT-0019)
- Added: a Server tab in the admin client: how long the server has run, accounts, players connected, marches on the map, calls answered, refused and failed, their average time, and march steps and failures (FEAT-0017)
- Fixed: a server built together with the rest of the workspace logged errors only; the log level is now set in the server itself (FEAT-0017)
- Added: the server logs one line per HTTP call (method, path, status, milliseconds) under a request id, and one per resolved march step under the march id (FEAT-0017)
- Fixed: a tap on a menu button was also taken as a click on the island, which cancelled a placement that was waiting for its tile (BUG-0001)
- Fixed: the grid lines were drawn across buildings, units and camps; they now lie under them (BUG-0002)
- Added: on Forgejo, a push to `main` builds and publishes the image and restarts the server, when the registry and environment secrets are set (FEAT-0010)
- Changed: local settings moved from `db/.env` to `infra/.env`; the `db/` folder is gone (FEAT-0010)
- Changed: `NEOWAR_TRUSTED_PROXY` also takes a network such as `172.18.0.0/16` (CR-0001)
- Changed: the GitHub workflow also lints the game client for the browser (FEAT-0010)

### M7 — PvP

- Added: raids — send a march to another player's island; every idle unit there defends, and a win carries off up to 20% of its gold, food and oil (FEAT-0011, FEAT-0012)
- Added: shields — a new island cannot be raided for 48 hours, and an island that lost a defence for 8; ordering a raid ends the raider's own shield (FEAT-0011)
- Added: a raid's report goes to both players, and a player raided while away is told at the next login (FEAT-0013)
- Added: in the game client, click another player's island to raid it, see who is shielded and for how long, and open a list of all your reports (FEAT-0014)
- Added: a `pvp` section in the game config for the loot share, the wounded shares and both shields (FEAT-0011)
- Changed: `GET /api/reports` also returns the raids on the caller's island (FEAT-0013)

### M6 — World map and PvE

- Added: a shared world map of 256×256 cells; every player's island is placed on it, at least six cells from any other (FEAT-0001)
- Added: the server keeps the map stocked with pirate camps and with gold, food, oil, gem and pearl fields (FEAT-0002)
- Added: fog of war decided by the server — a player is sent only what lies within 8 cells of their island (4 more per Communication Center level) or within 2 of their own marches (FEAT-0003)
- Added: marches — send units to a pirate camp or a resource field, and recall them; they arrive on time even if the server was restarted meanwhile (FEAT-0004)
- Added: the HQ level sets how many marches can be out at once; units on a march cannot be merged, moved or sent anywhere else (FEAT-0004)
- Added: pirate fights with a battle report, loot carried home by the march, and gathering up to what the march can carry (FEAT-0005)
- Added: a `world` section in the game config for all of the above (FEAT-0001)
- Added: the server tells a connected client, over a WebSocket, when its island, the map it can see, its reports or the config changed (FEAT-0006)
- Added: the world map in the game client — your island in the middle, the edge of the fog, pirate camps, resource fields and marches moving; click a camp or a field to send a force, with or without a hero, and recall it from the list of marches (FEAT-0007)
- Added: a march may take one hero, who lends bonuses to its fight and speed and earns the XP; three "Logistics" research nodes raise march speed per branch (FEAT-0008)
- Changed: units away on a march are greyed out on the island and are left out of an attack force (FEAT-0007)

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
