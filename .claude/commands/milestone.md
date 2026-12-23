---
description: Start, continue or finish a milestone (M0–M8) end to end
argument-hint: "<M0–M8> [start|continue|finish]"
---

# /milestone

Milestone: $ARGUMENTS

The milestones are in [docs/ROADMAP.md](../../docs/ROADMAP.md); how each is
built is in [docs/PLAN.md](../../docs/PLAN.md). Work them in order: don't
begin one while an earlier one is open unless I say so.

Before anything else, write a short plan in the shape of
[templates/milestone-plan.md](../templates/milestone-plan.md):

1. The milestone's **scope** and **exit check**, quoted from `docs/PLAN.md`
   and `docs/ROADMAP.md`, not paraphrased. A paraphrase is how a milestone
   gets closed early. Where a later milestone has only an outline row, expand
   it into a full section first and show me.
2. What it builds on: the crates, commands and state that exist, and what
   each needs added.
3. Design questions the documents leave open. Ask the ones that change what
   gets built; for the rest, say what you will assume.
4. What could break: earlier exit checks that must still pass, and state or
   config stored by an earlier build.
5. What is already done or uncommitted.

## Modes

- `start` — the plan above, then build in the order of
  [rules/workflow.md](../rules/workflow.md): shared config and state, rules,
  server, clients, documents; each layer tested before the next.
- `continue` — re-read the milestone's section and exit check, check
  `git status`, and pick up.
- `finish` — the exit check passes as a test, the gate
  ([rules/testing.md](../rules/testing.md)) is green, the browser client is
  rebuilt and the new screens tried by hand on a throwaway database
  ([rules/build-and-run.md](../rules/build-and-run.md)). Then the milestone's
  section in `docs/PLAN.md` (status, what was built, decisions, what was and
  was not tried by hand, balance findings), the design documents where they
  changed, and `docs/GOTCHAS.md`.

Say, for the exit check and for each new screen, whether it was demonstrated
and how. A check that was not made is written down as not made.

Don't commit; offer to when the milestone is finished.
