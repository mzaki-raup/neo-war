# CLAUDE.md

Behavioral guidelines to reduce common LLM coding mistakes. Merge with project-specific instructions as needed.

**Tradeoff:** These guidelines bias toward caution over speed. For trivial tasks, use judgment.

## 1. Think Before Coding

**Don't assume. Don't hide confusion. Surface tradeoffs.**

Before implementing:
- State your assumptions explicitly. If uncertain, ask.
- If multiple interpretations exist, present them - don't pick silently.
- If a simpler approach exists, say so. Push back when warranted.
- If something is unclear, stop. Name what's confusing. Ask.

## 2. Simplicity First

**Minimum code that solves the problem. Nothing speculative.**

- No features beyond what was asked.
- No abstractions for single-use code.
- No "flexibility" or "configurability" that wasn't requested.
- No error handling for impossible scenarios.
- If you write 200 lines and it could be 50, rewrite it.

Ask yourself: "Would a senior engineer say this is overcomplicated?" If yes, simplify.

## 3. Surgical Changes

**Touch only what you must. Clean up only your own mess.**

When editing existing code:
- Don't "improve" adjacent code, comments, or formatting.
- Don't refactor things that aren't broken.
- Match existing style, even if you'd do it differently.
- If you notice unrelated dead code, mention it - don't delete it.

When your changes create orphans:
- Remove imports/variables/functions that YOUR changes made unused.
- Don't remove pre-existing dead code unless asked.

The test: Every changed line should trace directly to the user's request.

## 4. Goal-Driven Execution

**Define success criteria. Loop until verified.**

Transform tasks into verifiable goals:
- "Add validation" → "Write tests for invalid inputs, then make them pass"
- "Fix the bug" → "Write a test that reproduces it, then make it pass"
- "Refactor X" → "Ensure tests pass before and after"

For multi-step tasks, state a brief plan:
```
1. [Step] → verify: [check]
2. [Step] → verify: [check]
3. [Step] → verify: [check]
```

Strong success criteria let you loop independently. Weak criteria ("make it work") require constant clarification.

---

**These guidelines are working if:** fewer unnecessary changes in diffs, fewer rewrites due to overcomplication, and clarifying questions come before implementation rather than after mistakes.

---

## Project-specific instructions: Neo War

Neo War is a persistent real-time merge-strategy game: an authoritative server
(`neowar-server`), a game client for desktop and browser (`neowar-client`), an
admin client (`neowar-admin`), and two library crates (`neowar-shared` for
rules, state and config; `neowar-net` for HTTP from both clients).

The documents in `docs/` are the requirements: `PROPOSAL.md` (what and why),
`DESIGN.md` (the game), `ARCHITECTURE.md` (the system), `ROADMAP.md` (the
milestones M0–M8) and `PLAN.md` (how each milestone is built, with its status
and the decisions made while building M0–M5). A change that forces a design
change updates its document in the same commit.

From M6 the work is tracked in four ledger files: `docs/TASKS.md` (what is to
be done, by id, with a checklist per item), `docs/CHANGELOG.md` (what was
done), `docs/CHECKLIST.md` (how far each milestone has got) and
`docs/DECISIONS.md` (why). A box is ticked, and a row marked `Completed`, only
after that check actually ran and passed.

### Non-negotiables

- **The server decides everything.** A client sends a command and shows the
  state it gets back. A rule checked only in a client is not a rule.
- **Game rules are pure and live in `neowar-shared`.** `settle`, `check` and
  `apply` take the time and the seed as arguments; they never read a clock,
  a random source, a file or the network. That is what lets the client preview
  a command and a battle report replay exactly.
- **Every number a designer might tune is in `GameConfig`**, not in code, and
  is validated when a config is saved.
- **New fields in stored state or config get `#[serde(default)]`**, so islands
  and configs saved by an earlier build still load.
- **One command, one transaction, one player row lock.** Timers are settled
  lazily when a command or a read arrives, not by a background job.
- **Passwords and tokens never reach a log, a document, a commit or chat.**
  Local credentials live only in the git-ignored `infra/.env`.
- **Commit and push only when the owner asks.** `origin` fetches from the
  owner's Forgejo (`git.zacx.net/owner/neo-war`) and pushes to it and to
  GitHub (`github.com/mzaki-raup/neo-war`); the repository is public on both.
  A commit for a ledger item ends with `Refs: <id>`.

### Where the rules are

Read the one for what you are about to do:

| File | Read it before you… |
|---|---|
| [.claude/rules/workflow.md](.claude/rules/workflow.md) | start a task or a milestone, or script an edit |
| [.claude/rules/testing.md](.claude/rules/testing.md) | run the gate, write a test, or call something done |
| [.claude/rules/build-and-run.md](.claude/rules/build-and-run.md) | build, run a server, or try the game in a browser |
| [.claude/rules/security.md](.claude/rules/security.md) | touch accounts, sessions, admin routes, commands or credentials |
| [docs/GOTCHAS.md](docs/GOTCHAS.md) | fix a bug or hit something odd: it may already be recorded |

Commands: [`/gate`](.claude/commands/gate.md) runs the definition of done and
reports; [`/milestone`](.claude/commands/milestone.md) starts, continues or
finishes a milestone. The [`rust-reviewer`](.claude/agents/rust-reviewer.md)
agent reviews a diff against the rules above.
