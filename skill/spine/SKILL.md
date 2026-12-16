---
name: spine
description: Use for any build, test run, lint or other check that takes more than a few seconds, and when asked how a build is going, why it failed, when it will finish or why it is slow. Watches the run with Spine so you get the first error at once instead of reading logs.
---

<!-- Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved. Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE. -->

# Spine

Spine watches builds on this PC. Its MCP tools are read-only and cost a few hundred tokens a call, far less
than reading a log.

## Start a run so it is watched

Wrap the command with `check.py` (installed in `%LOCALAPPDATA%\Programs\Spine`):

```powershell
python "$env:LOCALAPPDATA\Programs\Spine\check.py" run --in <project folder> --name <label> -- <command>
```

- It prints only the outcome: the exit code, the test summary and, on failure, why and the lines around it.
- **Only the command's real exit code can make a run pass.** `NOT A PASS:` (exit 2, state `unsure`) means the code
  was 0 but something says the tests did not all pass or run: none ran, fewer than collected, a failure the script
  swallowed, or only part of them ran (`resume`). Never report such a run as passed.
- Keep the same `--name` for the same kind of run: the next one then has a time estimate.
- For a long run, start it in the background, then call `wait_for_first_error`.

## Make sure your build is watched

The line above the prompt says `watching this build` or `not watching this build`. You can fix the second yourself,
without asking the user:

- best: run the command through `check.py` as above;
- for a build already running, or one you cannot wrap, call `watch_log` with the log file it writes;
- `watch_status` tells you whether Spine is following it.

## Save usage by default

1. **Wake, do not watch.** Start long runs in the background (`check.py run ...` as a background command) and do nothing
   until you are woken. To be woken at the first error rather than at the end, also run `check.py wait 60` in the
   background. Never poll, and never sit reading output.
2. **Read the digest, not the log.** A failure already comes as why, what to do and a few lines.
3. **Use known fixes.** If the answer says `known_fix` or `SEEN BEFORE`, try that first. After you fix a new failure,
   note it in one line: `check.py fixed "what fixed it"` (or `remember_fix`). Do not put secrets or names in the note.
4. **Resume, do not restart.** After a failed or cut-off run, `check.py resume --in <folder>` runs only what is
   unfinished: failed tests first, and build scripts skip the steps named in `SPINE_DONE` while the code is unchanged
   (`resume_plan` shows what is saved). Run the full check once before calling work done.
5. **Rerun only what changed.** After a fix run `check.py affected --in <folder>` instead of the whole build;
   `affected_plan` shows what it would run. It uses the rules in the project's `.spine.json`
   (`{"rules": [{"changed": "src/cart/*", "run": "npm test -- cart"}], "full": "npm test"}`), or for Python without
   rules, the `test_<name>.py` files. Run the full check once before calling work done.

## Which tool, when

| You want to know | Call |
| --- | --- |
| Has anything gone wrong yet? (while it runs) | `wait_for_first_error` |
| How far along, and when it finishes | `build_status` |
| Why it failed | `latest_failure` |
| Everything that went wrong, warnings too | `run_errors` |
| Why it is slow or looks stuck | `slow_spots` |
| Did this pass before, and how long does it take | `runs_history` |

## Use it well

- **Wait, do not poll.** `wait_for_first_error` blocks until an error, a stall or the end of the run. Call it again if
  it answers `"woke": "nothing new"`. Never loop on `build_status`.
- **React to the first error.** Start fixing while the rest of the run goes on, or stop your own run if the result can
  no longer matter.
- **Summary before logs.** Read `why`, `next` and `around` first. Open the full log only if they do not explain it, and
  then only the part around the first error. Plain `check.py` prints the log's path.
- **Paths and names are hidden** in tool answers (`<path>`, `<test>`, `<name>`). For exact names, use the output of your
  own `check.py run`, or `python check.py`.
- **A stall is not a failure.** Check `slow_spots` for the likely cause before stopping anything, and stop only runs
  you started yourself.
- **One failed test on a busy PC** may be a flake: run that test alone before changing code.
