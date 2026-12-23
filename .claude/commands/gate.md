---
description: Run the Neo War gate (fmt, clippy native and wasm, workspace tests) and report
argument-hint: "[crate] (default: the whole workspace)"
---

# /gate

Scope: $ARGUMENTS (empty means the whole workspace, which is the gate; a crate
name only narrows the test step).

Run the four commands in [.claude/rules/testing.md](../rules/testing.md), in
order. Stop a `neowar-server.exe` you started earlier first, by its process
id, or the build cannot replace it. Run long steps in the background rather
than letting them time out.

Report per step: pass or fail, and for a failure the command, the exit code
and the output that proves it. For the tests, give the count passed and
failed, and the line any exit-check bot printed.

Don't fix anything, don't weaken a check, and don't edit a test to make it
pass. End by saying that trying the change in the running game is not part of
this and still has to be done, and whether the browser build in `web/pkg` is
older than the client source.
