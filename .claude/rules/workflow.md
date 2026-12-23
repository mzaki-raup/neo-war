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
4. Where the design leaves a question open, ask, or decide the smallest thing
   that works and **write the decision down** in the milestone's section of
   `docs/PLAN.md`. Never settle a design question silently in code.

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
as a test, the gate is green, and the new screens were tried by hand — and its
section in `docs/PLAN.md` says:

- **Status**, with the date and what the exit check measured.
- **What was built.**
- **Decisions made while building**, each with its reason, especially where
  the design was changed, narrowed or postponed.
- **What was and was not tried by hand.**
- **Balance findings** from the bot, left for M8 to tune.

## After coding

1. Update the documents the change touches: the milestone's section in
   `docs/PLAN.md`, and `docs/DESIGN.md` or `docs/ARCHITECTURE.md` where they
   now say something untrue.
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
