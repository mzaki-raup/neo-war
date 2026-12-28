# Neo War

A persistent, real-time merge-strategy game written in Rust. You command an
island: merge identical units into stronger ones, fight bandit camps for loot,
build and upgrade a base, research a tech tree, and (from M6) march across a
shared world map.

The server decides everything. The clients — a game client for desktop and
browser, and an admin client — send commands and show the state they get back.

> **Status: in development.** Milestones M0–M7 of nine are built. What is left
> is hardening, and a week of play by a small group.

## What works today

| | Milestone | What you can do |
|---|---|---|
| ✅ | M0 Foundation | Workspace, CI, server with a health check against PostgreSQL |
| ✅ | M1 Accounts and admin | Log in from desktop or browser; one session per user; an admin creates and manages accounts |
| ✅ | M2 Island and merge | See your island and merge units, every merge decided by the server |
| ✅ | M3 Bandits, loot and config | Attack bandit camps, read the battle report, heal the wounded; the admin retunes the game live |
| ✅ | M4 HQ, buildings and training | Build an HQ, Camp and Barracks; train units that finish while you are offline |
| ✅ | M5 Tech tree and all branches | Research 18 tech nodes; navy and air force; Hospital and Repair Center; special forces; heroes |
| ✅ | M6 World map and PvE | A shared, fogged world map; marches on pirate camps and resource fields, with a hero if you like; they arrive on time even across a server restart |
| ✅ | M7 PvP | Raid another player's island for a share of its gold, food and oil; shields for new and beaten islands; reports for both sides, also when you were away |
| ⬜ | M8 Hardening and release | Balance, deployment, backup and restore; desktop releases that update themselves; "Play as guest": 15 minutes in a sandbox world against computer players, no account needed |

Each milestone ends with an automated check. M5's is a bot that starts from a
new account and, using only game commands, owns all 13 buildings, has
researched every tech node (21 since M6) and fields a unit of every branch within a
simulated day (usually three to twelve hours; every run differs). M6's are
a march that arrives on time across a server restart, and a check that a
player is never sent anything outside what they can see. M7's is two bots
that raid each other through a full cycle, meeting every shield rule.

## Screenshots

Taken from the browser client. The first two show the game's art; the others
are from the end of M5, M6 and M7, when coloured squares stood in for it.

**The island** — every building, a unit of every look, the wounded in red,
two in training, and bandit camps. The number is the level.

![The island](docs/screenshots/m8-island.jpg)

**The world map** — your island, resource fields, pirates, and a march on
its way to them.

![The world map](docs/screenshots/m8-world.jpg)

**Raided** — a rival's raid has just landed: the report from the defender's
side, what was taken, and the shield that follows.

![Being raided at M7](docs/screenshots/m7-raided.jpg)

**Raiding back** — the panel says who defends, what a win takes, and that
raiding ends your own shield.

![The raid panel](docs/screenshots/m7-raid.jpg)

**Sending a march** — pick the force and who leads it.

![The march panel](docs/screenshots/m6-march.jpg)

**Research** — every tech node with its effect, price and time.

![The research window](docs/screenshots/m5-research.jpg)

**Command Center** — hire heroes and choose who leads your attacks.

![The Command Center panel](docs/screenshots/m5-command-center.jpg)

**Attacking a bandit camp** — pick a force and see what it faces.

![The attack window](docs/screenshots/m5-attack.jpg)

## Layout

| Crate | What it is |
|---|---|
| `crates/neowar-shared` | Game rules, state and config. Pure: time and random seed are arguments, so the client can preview a command and a battle report replays exactly. |
| `crates/neowar-server` | The authoritative server: accounts, sessions, the command pipeline, storage, the admin API. Tokio, Axum, SQLx. |
| `crates/neowar-client` | The game client, for desktop and for the browser (WebAssembly). Bevy and egui. |
| `crates/neowar-admin` | The admin client: accounts, live game config with history and rollback, player inspector, server numbers. eframe and egui. |
| `crates/neowar-net` | HTTP for both clients, on desktop and in the browser. |

`migrations/` holds the database schema, `web/` the page that hosts the browser
client, `scripts/` the browser build, `docs/` the design.

## Running it

You need Rust (stable, edition 2024) and PostgreSQL.

1. Copy `infra/.env.example` to `infra/.env` (it is git-ignored) and set
   your database settings and the first admin account.

2. Start the server. It applies the migrations, creates the admin account on
   first start and listens on `127.0.0.1:8080` (change with `NEOWAR_LISTEN`).

   ```powershell
   cargo run -p neowar-server
   ```

3. Play from the desktop:

   ```powershell
   cargo run -p neowar-client
   ```

   or build the browser client once and open <http://127.0.0.1:8080/>:

   ```powershell
   ./scripts/build-web.ps1
   ```

   The browser build needs `rustup target add wasm32-unknown-unknown` and the
   `wasm-bindgen` CLI at the version in `Cargo.lock`. It takes about five
   minutes.

4. Manage accounts and tune the game with the admin client:

   ```powershell
   cargo run -p neowar-admin
   ```

The admin must change the bootstrap password at first login, and creates the
player accounts; there is no self-registration.

## Deploying

`infra/docker-compose.yml` runs the server and its PostgreSQL in Docker. It
expects a reverse proxy on an existing network named `docker_app_net`, which
reaches the server as `nw-server:8080` and ends TLS; nothing is published on
the host.

```bash
cd infra
cp .env.example .env    # set every change-me
docker compose -p neowar up -d
docker compose -p neowar --profile backup up -d    # daily dumps, kept 7 days
```

To restore a dump, stop the server, restore, and start it again. The script
only writes into an empty database; add the word `replace` after the file
name to put the backup in place of the game that is there. `docker exec
nw-backup ls -l /backups` lists the dumps; one of a few bytes is a failed one.

```bash
docker compose -p neowar stop nw-server
docker compose -p neowar --profile backup run --rm nw-backup "sh /restore.sh postgres_20270101_020000.sql.gz"
docker compose -p neowar start nw-server
```

The image, `git.zacx.net/owner/nw-server`, is built from the `Dockerfile` in
the repository root: the server with the browser client inside. On Forgejo, a
push to `main` that passes the gate builds it, and pushes it once the secrets
`REGISTRY_USER` and `REGISTRY_PASSWORD` are set. It restarts `nw-server` on
that commit only when the repository variable `NW_DEPLOY` is `true` and the
secret `DOTENV_PRODUCTION` (the whole `infra/.env`) is set.

Behind the proxy, set `NEOWAR_TRUSTED_PROXY` to the proxy's address or the
network's subnet, and have the proxy pass the player's address in
`X-Forwarded-For`; otherwise every player shares one login limit. Behind a
Cloudflare tunnel and Caddy, the site entry is:

```caddyfile
http://neowar.zacx.net {
    encode gzip zstd
    reverse_proxy nw-server:8080 {
        header_up Host {host}
        header_up X-Forwarded-Proto https
        header_up X-Forwarded-Host {host}
        header_up X-Real-IP {remote_host}
        # The peer is the tunnel, so the player's address is Cloudflare's.
        header_up X-Forwarded-For {http.request.header.CF-Connecting-IP}
    }
}
```

## Releasing the desktop client

The Windows game client is published as a release on both forges and
updates itself from the one it was downloaded from.

1. Set `version` under `[workspace.package]` in `Cargo.toml`, run
   `cargo check` so `Cargo.lock` follows, and commit; let CI pass.
2. Tag that commit `v<version>` and push the tag. `release.yml` on each
   forge builds `neowar-client-windows-x64.exe`, writes `SHA256SUMS.txt`
   and publishes both. A tag that does not match the version is refused.

A running client looks for a newer release when it starts and shows it on
its **Settings** button; **Update and restart** downloads it, checks it
against the published checksum and replaces the game. The server refuses a
client older than `MIN_CLIENT` in `crates/neowar-shared/src/version.rs`:
raise it only in a version whose release is already published.

## Developing

The definition of done is four commands, all green:

```powershell
cargo fmt --all --check
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

```powershell
cargo clippy -p neowar-client --target wasm32-unknown-unknown -- -D warnings
```

```powershell
cargo test --workspace
```

The server tests need the PostgreSQL from `infra/.env`; each test creates and
uses its own database.

## Documents

| | |
|---|---|
| [docs/PLAYERS.md](docs/PLAYERS.md) | For players: signing in, the first steps, reporting a problem |
| [docs/PLAY_WEEK.md](docs/PLAY_WEEK.md) | For the owner: the week of play that finishes M8 |
| [docs/PROPOSAL.md](docs/PROPOSAL.md) | What the game is and why |
| [docs/DESIGN.md](docs/DESIGN.md) | The game design |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | How the system is built |
| [docs/ROADMAP.md](docs/ROADMAP.md) | The milestones |
| [docs/PLAN.md](docs/PLAN.md) | How each milestone was built, with decisions and findings |
| [docs/TASKS.md](docs/TASKS.md) | The work ledger: what is to be done, by id |
| [docs/CHECKLIST.md](docs/CHECKLIST.md) | How far each milestone has got, and what was not checked |
| [docs/CHANGELOG.md](docs/CHANGELOG.md) | What was done |
| [docs/DECISIONS.md](docs/DECISIONS.md) | Why things are the way they are |
| [docs/GOTCHAS.md](docs/GOTCHAS.md) | Traps already found |

`Ideas.md` and `Proposal.md` in this folder are the original notes the design
grew from.

## License

[MIT](LICENSE)
