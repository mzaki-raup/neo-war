# Build and run

## The pieces

| Command | Does |
|---|---|
| `cargo run -p neowar-server` | The server. Reads `infra/.env`, applies migrations, serves the API and the browser client from `web/`. |
| `cargo run -p neowar-client` | The game client on the desktop. |
| `cargo run -p neowar-admin` | The admin client. |
| `scripts/build-web.ps1` | Builds the game client for the browser into `web/pkg` (git-ignored). |

The browser build takes about five minutes and produces a 52 MB wasm file
(10 MB gzipped). Run it in the background, and only when the client changed.
It needs the `wasm32-unknown-unknown` target and the `wasm-bindgen` CLI that
matches `Cargo.lock`; the script's header says how to install both.

## Settings the server reads

`PG_HOST`, `PG_PORT`, `POSTGRES_DB`, `POSTGRES_USER`, `POSTGRES_PASSWORD`,
`NEOWAR_LISTEN`, `NEOWAR_WEB_DIR`, `NEOWAR_ADMIN_USERNAME`,
`NEOWAR_ADMIN_PASSWORD`, `NEOWAR_TRUSTED_PROXY` (optional). They come from `infra/.env`; a variable set in the
environment wins over the file.

## Trying a change by hand

Never against the owner's `neowar` database. Use a throwaway one:

1. Create a database named `neowar_webcheck`.
2. Start the server with `POSTGRES_DB=neowar_webcheck`,
   `NEOWAR_LISTEN=127.0.0.1:18080` and a made-up admin name and password for
   this run only. Run it in the background and note its process id.
3. The bootstrap admin must change its password at first login. Set up
   whatever state the check needs through the API (resources through the
   admin grant route) rather than by playing for an hour.
4. Open `http://127.0.0.1:18080/` and try the screen.
5. Stop **that** server by its process id, and drop `neowar_webcheck`.

Read values out of `infra/.env` one at a time
(`tr -d '\r' < infra/.env | grep '^NAME=' | cut -d= -f2-`), straight into the
command that needs them. Never `eval` or `source` the file, and never print a
value.

## Things that waste time

- A running `neowar-server.exe` locks its own file: a rebuild fails with
  "Access is denied" until it is stopped.
- The server serves whatever is in `web/pkg`. After a client change the
  browser shows the old build until `scripts/build-web.ps1` has run again.
- Use `localhost`, not `127.0.0.1`, for PostgreSQL on this machine
  ([GOTCHAS](../../docs/GOTCHAS.md)).
