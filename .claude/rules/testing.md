# Testing rules

## Definition of done (the gate)

```bash
cargo fmt --all --check
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo clippy -p neowar-client --target wasm32-unknown-unknown -- -D warnings
```

```bash
cargo test --workspace
```

All four, every time, not only the crate that changed. The second clippy run
matters: the game client also ships to the browser, and code that compiles
natively can fail there.

CI runs on both forges. On Forgejo (`.forgejo/workflows/ci.yml`, the owner's
Windows runner) it is all four, with `--locked -j 4`, and the tests use the
runner's PostgreSQL through the repository secrets `NEOWAR_CI_PG_USER` and
`NEOWAR_CI_PG_PASSWORD`. On GitHub (`.github/workflows/ci.yml`, Linux with a
PostgreSQL container) it is the first, second and fourth. A change to one
workflow's steps is usually owed to the other.

Then the change is tried in the running game — see
[build-and-run.md](build-and-run.md). A passing test suite never stands in for
that; if a screen was not tried by hand, say so and name it.

## What the tests need

- The server tests need the local PostgreSQL from `db/.env`. Each `TestApp`
  creates its own `neowar_test_<uuid>` database, with a `TestClock` and a
  bootstrap admin, so tests run in parallel and never touch the `neowar`
  database.
- Rules tests in `neowar-shared` need nothing: time and seed are arguments.

## What to write

- A bug fix starts with a test that reproduces it.
- A new rule gets unit tests in `neowar-shared` for the accepted case and for
  each refusal it can return, and a server test when it involves storage,
  time passing or more than one request.
- **Something that finishes later is tested across a logout**: start it, move
  the `TestClock`, log in again, and assert it is done (see
  `training_started_before_logging_out_is_done_at_the_next_login`).
- **Each milestone's exit check is a test**, usually a bot that starts from a
  new account and uses only game commands. It prints what it reached and how
  long it took; those numbers go into `docs/PLAN.md`.
- Anything random is tested with a fixed seed, and a battle report is tested
  by replaying it.

## What never to do

- Never weaken, skip or delete a test to get green. Report what you could not
  fix.
- Never restructure code only to pass a test. If a test looks wrong, say why
  and ask.
- Never claim a check that did not run. "Not tried by hand" is an acceptable
  line in a report; an implied pass is not.
