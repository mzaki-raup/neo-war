# Working on this project

The root [CLAUDE.md](../../CLAUDE.md) holds the general behaviour: state
assumptions, keep it simple, change only what the request needs, verify. This
file is how that plays out here.

## Before coding

1. Read the section of `docs/DESIGN.md` or `docs/ARCHITECTURE.md` for the
   area, and the milestone's section in `docs/PLAN.md`.
2. Check [docs/GOTCHAS.md](../../docs/GOTCHAS.md) for the area.
3. Say what will change, in which crates, and what could break — including
   state and configs already stored by an earlier build.
4. Find the item in [docs/TASKS.md](../../docs/TASKS.md). Work with no item
   gets one filed first, with the next free id; read that file's `## Format`
   section before filing.
5. Where the design leaves a question open, ask, or decide the smallest thing
   that works and **write the decision down** as a record in
   [docs/DECISIONS.md](../../docs/DECISIONS.md), marked interim. Never settle
   a design question silently in code.

## Order of work

A feature is built from the inside out, and each layer is checked before the
next:

1. Config and state in `neowar-shared` (with `#[serde(default)]` and
   validation) → shared tests.
2. Rules: `check`, `apply`, `settle` → rule tests for the accepted case and
   every refusal.
3. Server: routes, storage, migrations → server tests, including the
   milestone's exit check.
4. Clients: the game client, and the admin client when an admin needs to see
   or change it → the gate, then tried by hand.
5. Documents.

## Milestones

Milestones are worked in the order of `docs/ROADMAP.md`. [`/milestone`](../commands/milestone.md)
drives one. A milestone is done when its exit check from `docs/PLAN.md` passes
as a test, the gate is green, and the new screens were tried by hand. Then:

- every item under its task version in `docs/TASKS.md` is `Completed`, with a
  box left open and a reason in **Notes** for any check not made;
- `docs/CHECKLIST.md` has the date and what the exit check measured under the
  milestone's heading, and each row's state and what was **not tried by
  hand**;
- `docs/CHANGELOG.md` has a line per change;
- `docs/DECISIONS.md` has a record for each decision made while building,
  especially where the design was changed, narrowed or postponed;
- balance findings from the bot go into the Notes of the milestone's items,
  for M8 to tune.

`docs/PLAN.md` is the record of M0–M5 and is not extended for later
milestones.

## After coding

1. Update the documents the change touches: the item's boxes and state in
   `docs/TASKS.md`, a line in `docs/CHANGELOG.md`, the row in
   `docs/CHECKLIST.md`, a record in `docs/DECISIONS.md` for a decision, the
   `README.md` when what works or how to run it changed, and `docs/DESIGN.md`
   or `docs/ARCHITECTURE.md` where they now say something untrue.
2. Record any new trap in `docs/GOTCHAS.md`.
3. Clean up: stop servers you started (by process id), drop throwaway
   databases, close browser tabs.
4. Summarise what changed, what was verified and how, and what was not.
5. Commit only when asked.

## Editing files safely

- Prefer the Edit tool. A scripted patch is for many edits to one large file.
- A patch script asserts that each snippet it replaces occurs exactly once,
  and writes nothing unless every assertion holds. `cargo fmt` reflows code,
  so a snippet copied before formatting may no longer match.
- Python on Windows writes CRLF unless the file is opened with `newline='\n'`.
- Quote heredocs (`<<'EOF'`): a double-quoted shell string eats backticks and
  `$`, and both Rust and Markdown are full of them.
- New functions go before the `#[cfg(test)] mod tests` block.
