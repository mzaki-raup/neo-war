# The week of play

M8 is finished when **a small group plays for a week without data loss or a
blocking bug** ([ROADMAP](ROADMAP.md)). This page is for the owner: what to do
before, each day, and at the end. The players get [PLAYERS.md](PLAYERS.md).

The `docker` commands run on the Mac that hosts the game.

## Before the first day

- [ ] **Backups run.** From the folder of the checkout:

  ```bash
  git pull
  ```

  ```bash
  docker compose -p neowar -f infra/docker-compose.yml --profile backup up -d --force-recreate nw-backup
  ```

  ```bash
  docker exec nw-backup sh /backup.sh
  ```

  The last lines say `done` and list a dump that is not empty.
- [ ] **Players are told apart behind the proxy.** Press **Play as guest** on
  the computer, and within a minute on a phone that uses mobile data. Both
  must start. "A guest game was just started from here" on the second one
  means that all players share one login limit: twenty wrong passwords from
  anyone would then lock out everybody for 15 minutes. The fix is in the
  [README](../README.md) (`NEOWAR_TRUSTED_PROXY` and `CF-Connecting-IP`).
- [ ] **The admin client reaches the live server.** Start it, and put
  `https://neowar.zacx.net` in **Server**:

  ```powershell
  cargo run -p neowar-admin
  ```

- [ ] **One account per player**, three to ten of them, made on the
  **Accounts** tab with the role `player` and a password of its own. Send
  each player their name and password privately, with a link to
  [PLAYERS.md](PLAYERS.md). Have them sign in only once the version with
  CR-0037 is live: an island gets its place at the first sign-in, within 16
  cells of one that exists. An old account that nobody plays counts as well,
  so with several of those the group may land in more than one place.
- [ ] **A fresh account for yourself** if you want to play along. An island
  filled up with God Mode would beat everyone; do not raid with it.
- [ ] **Write down** the day it starts and who plays.

## Each day

Five minutes, at about the same time.

- [ ] **Server tab** of the admin client: **failed in the server** and **march
  loop failures** are 0. "Refused" is normal. "Running for" that is shorter
  than expected means a restart: a deploy, or a crash.
- [ ] **Errors since yesterday** — nothing is printed on a good day:

  ```bash
  docker logs --since 24h nw-server 2>&1 | grep -E "ERROR|WARN|panicked"
  ```

- [ ] **Last night's backup** is there, and not much smaller than the one
  before (they are made at 02:00 UTC):

  ```bash
  docker exec nw-backup ls -lh /backups
  ```

- [ ] **Ask the players** what annoyed them, and write each answer down with
  the name and the time.

| Day | Played | Failed | Errors | Backup | What was reported |
|---|---|---|---|---|---|
| 1 | | | | | |
| 2 | | | | | |
| 3 | | | | | |
| 4 | | | | | |
| 5 | | | | | |
| 6 | | | | | |
| 7 | | | | | |

## During the week

- **Fixes may go out.** A push to `main` that passes the checks restarts the
  server; players see "No connection to the server" for a moment and go on.
  Nothing on an island is lost.
- **Leave the numbers alone** unless something is unplayable. A change of the
  game settings halfway makes the week hard to judge.
- **God Mode** only to give back what a bug took from a player.

## If it goes wrong

| What | Do |
|---|---|
| The page does not open | `docker ps`: are `nw-server` and `nw-postgres` up? Then `docker logs --tail 50 nw-server` |
| A player cannot sign in | **Reset password** on the Accounts tab; after too many tries they wait 15 minutes |
| A player lost something | Keep the time and the name. Look at the island on the **Player** tab, and copy the log before the next deploy, which starts a new one |
| Everything is lost or wrong | Stop the server first, then restore a dump as the [README](../README.md) says. Everything since that dump is gone |

## At the end

M8 is met if, after seven days:

- [ ] at least three people played on at least five of the days;
- [ ] no island, unit or resource was lost that a rule does not explain;
- [ ] nobody was stopped from playing by a bug that had no way around it.

What the players reported becomes items in [TASKS.md](TASKS.md). If data was
lost or a bug blocked play, fix it and start a new week.
