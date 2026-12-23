# Template — milestone plan

Write this out before starting a milestone, and keep it in the session, not as
a committed file. What survives is the ledger: the items in `docs/TASKS.md`,
the rows in `docs/CHECKLIST.md`, and the records in `docs/DECISIONS.md`.

```markdown
# M<n> — <name>

**Ledger:** docs/TASKS.md items <ids>, under `## v<x.y.z>`

## Scope and exit check (quoted)

<the milestone's row or section from docs/PLAN.md and docs/ROADMAP.md,
verbatim>

## Builds on

- `neowar-shared`: <config, state, commands that exist> → <what is added>
- `neowar-server`: <routes, tables> → <new routes, migrations>
- `neowar-client` / `neowar-admin`: <screens> → <new screens>

## Open questions

- <question> — ask / assume <x> because <reason>

## Steps, each with its check

1. Config and state → verify: shared tests, old state and config still load
2. Rules → verify: a test for the accepted case and each refusal
3. Server → verify: server tests, including the exit check
4. Clients → verify: the gate (native and wasm)
5. By hand → verify: <which screens, doing what>
6. Documents → verify: TASKS, CHECKLIST, CHANGELOG, DECISIONS, README

## Stored data

New fields in `PlayerState` or `GameConfig` and their defaults; new tables and
their migration; anything that moves or is renamed, and how data saved by the
previous build still loads.

## Trust and concurrency

What a player could gain by sending a command the client would never send;
what each response reveals; which rows are locked, in what order.

## What else could break

Earlier milestones' exit checks; other callers of changed functions.

## At the end

| Check | How it was demonstrated | Met? |
|---|---|---|
| Exit check (verbatim) | <test name and what it printed> | yes / no |
| Gate | fmt, clippy native, clippy wasm, tests: <count> | yes / no |
| <screen> | tried in the browser / not tried | yes / not made |
```
