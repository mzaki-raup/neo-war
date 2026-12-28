# Gotchas

Every trap this project has already fallen into, so nobody falls into it
twice. Read the section for your area before fixing a bug. Add an entry for
each new mistake: a bold lead naming the trap, the symptom as it appeared,
then the fix.

## Local environment and database

- **PostgreSQL on this machine answers on `localhost`, not `127.0.0.1`.**
  Connections to `127.0.0.1` failed authentication while the same credentials
  worked through `localhost`. `PG_HOST` in `infra/.env` is `localhost`; keep it.
- **`infra/.env` had CRLF line endings.** Values read with `cut` carried a
  trailing `\r` and the password was refused. Strip it when reading:
  `tr -d '\r' < infra/.env | grep '^NAME=' | cut -d= -f2-`.
- **`psql` is not on `PATH`.** It is at
  `C:\Program Files\PostgreSQL\18\bin\psql.exe`.

## Build and tools

- **`wasm-bindgen` is not on `PATH` after `cargo install`.**
  `scripts/build-web.ps1` falls back to `~/.cargo/bin/wasm-bindgen.exe`. Its
  version must match the `wasm-bindgen` version in `Cargo.lock`.
- **A running server locks its own exe.** A rebuild fails with "Access is
  denied" until the server started earlier is stopped.
- **The browser shows the old client after a code change.** The server serves
  `web/pkg`, which only `scripts/build-web.ps1` updates.

## CI

- **Bevy does not build on a bare Linux runner.** The first GitHub run failed
  in `libudev-sys`: "pkg-config exited with status code 1 … Package libudev
  was not found". The workflow installs `pkg-config libasound2-dev libudev-dev
  libwayland-dev libxkbcommon-dev` before any cargo step.
- **Forgejo runs `.github/workflows/` when there is no `.forgejo/workflows/`.**
  The GitHub workflow therefore also ran, and failed, on the Forgejo runner.
  Forgejo now has its own workflow; the two are kept in step by hand.
- **`on: push:` with only `tags-ignore` never runs for a branch push.** The
  first Forgejo workflow was pushed and nothing started. A push filter that
  names only tags leaves branches unmatched; give it `branches: ['**']`.


- **`DROP DATABASE … WITH (FORCE)` can be refused for a role that is not a
  superuser.** On the Forgejo runner one test in seventeen failed in its
  cleanup with "permission denied to terminate process": another role's
  session (most likely an autovacuum worker) was in the test database, and
  only its owner or a member of `pg_signal_backend` may end it. The harness
  now retries the drop for a few seconds. A database left behind is named
  `neowar_test_<uuid>`.
- **Forgejo masks secret values anywhere in its logs.** With the CI database
  user named like the project, crate names in the log read `***-server`.

## Rust and lints

- **Clippy `type_complexity` on table-shaped test or default data.** A long
  tuple type in a `let` fails `-D warnings`. Name it with a local `type`.
- **Clippy `large_enum_variant` on client state enums.** Box the large
  payloads.
- **A closure that needs `&mut self` while a field of `self` is borrowed**
  (egui screens). Clone the small value out first, or set a flag inside the
  closure and act on it after.

## Game client (Bevy and egui)

- **Countdowns must use `Time<Real>`.** With the default game-frame `Time`,
  countdowns ran slow whenever the browser throttled frames.
- **What egui says about the pointer is a frame old.** The egui pass runs in
  `PostUpdate`, so `is_pointer_over_egui` and `egui_wants_pointer_input`
  answer for where the pointer was last frame. A tap arrives and presses in
  one frame, and the island took the press as its own (it cancelled a
  placement the player was about to pick). `pointer_over_ui` in `main.rs`
  asks instead, in `PreUpdate`, whether the cursor is over an egui window
  now (`layer_id_at`, leaving out the background layer, which covers the
  whole screen).
- **A 2D gizmo is drawn over every sprite**, whatever its depth. The grid
  lines are sprites for that reason; only the outlines that should sit on
  top are gizmos.
- **A push connection sends its token only when it is polled.** `Events`
  has no thread of its own: the socket opens in the background, but the token
  goes out from `poll()` when it sees the `Opened` event. A test that opens a
  connection and then waits on something else waits for ever.
- **A resource that is not `Send` in the browser cannot be a `Resource`.**
  The WebSocket handle is one; it lives in a non-send resource
  (`init_non_send`, `NonSendMut`) beside the world screen's ordinary one.
- **In a browser, Bevy's window cancels the browser's own handling of every
  key press unless `prevent_default_event_handling` is `false`.** Left on,
  Ctrl+V never raises the `paste` event that bevy_egui's text fields listen
  for, so nothing can be pasted.

- **A program that starts its replacement is still holding its own file
  for a moment.** After an update the new game could not delete
  `neowar-client.exe.old` at start, because the old one had not finished
  exiting. `remove_old_version` in `update.rs` tries for ten seconds on a
  thread of its own.
- **The desktop window takes no background clicks.** Driving the desktop
  client from automation needs real mouse input on its window (full-screen
  control), and a window the owner minimised cannot be captured at all.
- **`AccumulatedMouseMotion` is not how far the pointer went.** It is the
  mouse's raw movement, in another unit than window pixels, and a pointer
  placed by automation reports far too much of it: a drag of 200 pixels
  threw the view off the island. `move_camera` moves the view by the
  difference of `Window::cursor_position` between frames.
- **Typed keys do not reach the desktop client's fields from automation;
  a paste does.** Put the text on the clipboard and press Ctrl+V.

## Driving the browser client from automation

- **Typed keys are dropped until a frame is forced.** Click the field, take a
  zoom or screenshot, then send the keys; check the field before submitting.
- **A scripted pointer move is ignored**: a `pointermove` made in JavaScript
  carries no coalesced events, and the window drops it. A scripted
  `pointerdown` does carry its position.
- **To drive a drag, script all of it.** The automation's own drag never
  reaches the game. Give each scripted `PointerEvent` a `getCoalescedEvents`
  that returns the event itself and the move is taken; send `buttons: 1`
  while held. End every `pointerdown` with a `pointerup`, or the button stays
  down and no later press is seen. With the pane hidden the page draws no
  frame on its own: take a zoom between the press, each move and the
  release, or all of them land in one frame and nothing is dragged.
- **The browser takes Tab unless the page stops it.** The window lets the
  browser handle key presses (so Ctrl+V pastes); `web/index.html` cancels
  Tab alone, or the keyboard leaves the canvas.
- **A screenshot is too slow to show a movement.** Copy the canvas in the page
  instead: `drawImage` it to a second canvas inside `requestAnimationFrame`,
  a few dozen times, then lay the copies side by side over the page.
- **A single wait is capped at 10 seconds.** Chain several for a longer one.
- **With the browser pane hidden, typed text never arrives.** Send it as key
  presses, one character at a time, and use test passwords made of lower-case
  letters and digits.
- **Clicks in quick succession are dropped.** Hover, wait a second, click;
  and wait a second between two clicks on the same button.
- **Signing in without typing.** When typed keys will not arrive at all, run
  the login in the page (`fetch('/api/auth/login', …)`) and store
  `<name>\n<token>` under `neowar.session`, the "stay signed in" key, then
  reload. Throwaway accounts only.
- **The M5 bot needs gold to be the scarce resource.** It trains with
  whatever is left at the end of every step, so when food or oil runs out
  before gold, training eats them and research never gets its price: the
  bot then misses its day. A default that makes gold plentiful (a strong
  Mint) shows up as that test failing some runs, not all. Since BUG-0021 it
  neither upgrades nor trains more while a new node only wants paying for.

## Patch scripts and text editing

- **A snippet copied before `cargo fmt` may not match after it.** A patch
  script aborted on a test line that formatting had reflowed. Assert every
  snippet occurs exactly once and write the file only if all do, so a failed
  run changes nothing.
- **Python writes CRLF on Windows** unless the file is opened with
  `newline='\n'`.
- **`git stash pop` writes the files back with CRLF** (`core.autocrlf`),
  while the working tree is otherwise LF: a patch script then finds none of
  its snippets. Strip them again (`sed -i 's/\r$//'`), and count endings
  with Python on the bytes: `grep -c $'\r'` in Git Bash counts every line.

## Testing

- **A bot test's outcome is random, so one green run proves little.** The
  server draws a new seed for every command. The M5 exit bot passed locally
  and failed in CI with "no Air unit on the island"; run 19 times it failed 6.
  Run a bot test twenty times before trusting it, and make its goal something
  the bot works towards, never something asserted after it stops. Twenty runs
  still miss a fault of a few in a hundred: the rules are pure, so the same
  bot written against `rules::apply` plays a thousand seeds in seconds.
- **Running a bot test in a tight loop exhausts Windows' network ports.**
  After about twenty runs every test failed with "Only one usage of each
  socket address … (os error 10048)": each request opens a new connection.
  It clears by itself in a couple of minutes; pause ten seconds between runs.
- **The test server runs no background loops.** `TestApp` serves the routes
  only; a test calls `world::run_due` and `world::populate` itself after
  moving the clock. A loop on a real timer would race the test: `SKIP LOCKED`
  makes a pass return while another still holds a march, and the test would
  then read a state that is about to change.
- **`tracing_subscriber::fmt::init()` shows errors only in a workspace build.**
  With the `env-filter` feature on it takes the level from `RUST_LOG` and
  falls back to errors; Bevy turns that feature on for every crate built in
  the same `cargo` call, so the server left by `cargo test --workspace` was
  silent while `cargo run -p neowar-server` and the Docker image were not.
  `main.rs` now gives the level itself.
- **A test that reads the log must use `capture_log`.** With exactly one
  `tracing` subscriber alive, the thread that reaches a log line first decides
  for every thread whether it is on, and a test running beside it without a
  subscriber decides "off": the log test passed alone and failed with the
  rest of its file. `capture_log` keeps a second subscriber alive for that.
- **`TestApp::restart` makes earlier clients useless.** The new server
  listens on a new port; sign in again through `app.login`.
- **`Option` fields of state moved out by a comparison in a test.** Compare by
  reference (`as_ref()`), or the state cannot be used afterwards.

## Stored state and config

- **Never write a schema name in a query.** The guest sandbox is the same
  tables in the schema `sandbox`, and what keeps it apart from the real
  world is only that its pool's search path names that schema. A query
  that says `public.users` would read the real world from the sandbox.
  A new migration runs in both schemas, for the same reason unqualified.

- **A config or island saved by an earlier build must still load.** Every new
  field has needed `#[serde(default)]`; when building specs moved from named
  fields to a map in M5, an M4 config fell back to the default table by the
  same mechanism.

- **A push test that waits a fixed moment for an event fails on a busy
  machine.** `an_event_reaches_the_players_who_can_see_it_and_nobody_else`
  gave events 300 ms and failed once in a full parallel run. Where events
  are expected, the tests now wait for that many (`told`); the fixed moment
  (`pushed`) is only for asserting that nothing comes.

## Deployment

- **`pg_dump` must be as new as the server.** The backup container uses the
  PostgreSQL image of the same major version, not a small image with whatever
  client its package manager has.
- **In a shell pipe only the last command's failure counts.** `pg_dump | gzip`
  succeeds when `pg_dump` does not, `set -e` or not; it takes
  `set -o pipefail`, which the Alpine shell has.
- **From PostgreSQL 18 the image's data folder moved.** The volume is mounted
  at `/var/lib/postgresql`, not `/var/lib/postgresql/data`.
- **Behind Cloudflare tunnel and Caddy, `X-Forwarded-For` is the tunnel's
  address** unless Caddy is told to pass `CF-Connecting-IP`. Without that,
  and `NEOWAR_TRUSTED_PROXY`, twenty wrong passwords from anyone lock every
  player out for fifteen minutes.
- **`git.zacx.net` is behind Cloudflare, which refuses uploads over 100 MB.**
  An image layer larger than that cannot be pushed through it; my-money-flow
  pushes to Forgejo's container address instead.
- **The backup test runs `pg_dump` and `psql`**, which must be of the
  server's major version or newer. It looks in `NEOWAR_PG_BIN`, then where
  the Windows installer puts them (not on the path), then on the path. The
  GitHub runner's own are older, so that workflow installs version 18.
- **Docker Compose takes a variable from the shell before `infra/.env`.** The
  Forgejo workflow once set the test database's `POSTGRES_DB`, `POSTGRES_USER`
  and `POSTGRES_PASSWORD` for every job, so the first deploy created the
  production PostgreSQL with the test account and no `neowar` database, while
  the server (which reads `env_file`) asked for `neowar`. Those settings now
  sit on the `check` job only. The official image reads them only when its
  volume is empty, so a volume created wrongly has to be removed.
- **The page, its script and the game file only work as one build.** The
  script `wasm-bindgen` writes has the functions that build's game file
  asks for. Cloudflare let browsers keep the script for four hours and not
  the game file, so after a deploy the page stayed empty (BUG-0006). The
  server answers every file of `web/` with `Cache-Control: no-cache`, but
  Cloudflare replaces that with `max-age=14400` on `.js` (not on the page
  or the `.wasm`) and keeps its own copy too. So `web/index.html` reads the
  game file's `Last-Modified` and imports the script as
  `neowar-client.js?v=<that date>`: a new build is a new address.

- **An answer sent before the request body arrived closes the connection.**
  A handler whose sign-in check fails never reads the body. If the body is
  still on its way when the answer goes out, the server drops the
  connection, and the client's next request on it fails ("connection was
  aborted", os error 10053 on Windows). It depends on timing: one test
  failed once in CI after months of passing (BUG-0007). `read_body_first`
  in the server's `lib.rs` takes in the body before anything answers; keep
  it the outermost thing a request with a body meets.

- **A dropped SQLx transaction rolls back a moment later, not at once.** A
  handler that returns an error after `SELECT … FOR UPDATE` has answered
  before the lock is gone. Something that skips locked rows straight after
  (the march loop uses `SKIP LOCKED`) then misses that row: one test failed
  once on a slow GitHub runner (BUG-0008). Call `tx.rollback().await` before
  such a return where the next step depends on the lock being free.
