# Spine: build monitor

**Spine by nazmur**: a lightweight build watcher that lets you and your AI see progress, catch the first error
instantly, and find slow spots without reading logs.

**[Download the latest release](../../releases/latest)** · Windows · no administrator rights · tells you about updates

![Spine's window](docs/window.png)

A small Windows program that watches your builds and tests and shows, live: the step it is on, roughly how long is left,
the first error with the lines around it, and what is slow or stuck. It runs on your PC, on `127.0.0.1` only. No
account, no AI needed, nothing uploaded. Its only outside request is the update check below.

It also gives AI coding tools such as Claude a cheap way to know what happened, without reading whole logs.

## Get it

1. Download `Spine-Setup.exe` from the [latest release](../../releases/latest) and run it. It installs for your user only,
   with no administrator rights, and closes a running copy by itself.
2. Press **Install**. That is all: Spine opens, starts with Windows, tells you when there is an update, and connects itself to
   Claude if Claude is on this PC. In the desktop app, ordinary chats (any plan) can then ask it about your builds after a
   restart of the app; in Claude Code you also get the line and panel above the chat box. The connector is built into
   `spine.exe`, so nothing else needs installing.

Spine opens in its own small window (about 15 MB of memory): tabs for the current step, errors, details and slow spots,
arrows to look at past runs, and buttons to open the log, copy a summary, free memory or stop it. "Web" opens the same
information as a page in your browser.

Uninstall it from Windows **Installed apps**. It removes everything it added and keeps your run history unless you say
otherwise. `spine-windows.zip` is the program without an installer. It is not code-signed, so Windows SmartScreen may ask
you to confirm.

| Command | Does |
| --- | --- |
| `spine.exe` | start it and open the window |
| `spine.exe --background` | start it with no window |
| `spine.exe --stop` | stop it |

## Overall progress

When Claude Code works from a to-do list, Spine shows one bar for the whole job: steps done, what it is on now, and the
time left judged from earlier steps. It needs **Connect Claude**, and no AI calls of its own.

## Updates

The window has a **Check for updates** button. An installed Spine also looks by itself: a minute after it starts,
then every few hours, it asks GitHub for the latest release. When there is a newer one it says so and installs it only
when you press. Nothing about your PC is sent. In `%LOCALAPPDATA%\Spine\config.json`, `{"auto_update": false}` stops
the checks and `{"update_without_asking": true}` installs without asking. The zip version does not update itself.

## A window for each task

When Claude works on something (a to-do list or a watched build), Spine opens a small window for it, in its own colour,
up to four at once, without taking your keyboard. Close one and that task gets no more. A finished one leaves after a
few minutes; a failed one stays for two hours. `{"auto_windows": false}` in the same file turns them off.

## Use it with any project

The easiest way is to run a command through `check.py` (needs Python 3.10+):

```powershell
python "$env:LOCALAPPDATA\Programs\Spine\check.py" run --in C:\code\my-project --name tests -- npm test
```

It prints only the outcome, and the window shows the run live. The same `--name` gets a time estimate next time.
**What "Passed" means.** For a run started through `check.py`, the command's own exit code decides, never words in the
log. Exit code 0 is still shown as **Not proven** when no tests ran, fewer reported than were collected, a test failed
but the script hid it, a Rust test program quit early, or `resume` ran only the unfinished part. A killed run is
**Ended**, never Passed. The first time a project's `.spine.json` is used (and after it changes), allow its commands with
`check.py trust --in <folder>`.

`python check.py` shows where things stand; `python check.py wait` returns the moment an error or a stall shows up.

You can also just write a log file. The monitor follows:

- files listed one per line in `%LOCALAPPDATA%\Spine\watch.txt`;
- `*.log` files in the folders named in your `profiles.json`;
- build-like logs in Claude Code's temporary session folders.

Errors go to the same name ending in `.err`, if you split them.

It understands pytest, Cargo, TypeScript, npm, MSBuild, Gradle, CMake, Go, Docker, PyInstaller and more. For its own
steps, a build script prints lines like these (see `examples/build.ps1`):

```
=== Building ===
[time] compile: 0:12
[time] tests: 1:03
Done: build finished
```

## Settings

Put these in `%LOCALAPPDATA%\Spine` (all optional, see `examples/`):

- `profiles.json`: per project: `name`, `folder` (part of its log path), `logs`, `errors` (extra patterns that mean
  failure), `steps` (in order) and `junit` (a test report it writes).
- `config.json`: `github_repo` (follow its GitHub Actions runs, needs a signed-in `gh`), and `hide_words`.

It uses port 8765. If another program holds that, it takes the next free one and `check.py` and the connector find it
by themselves. `port` in `config.json` or `SPINE_PORT` picks another, and `SPINE_DATA` moves the data folder.

## Use it from Claude or another MCP client

Tick **Connect Claude Code** in the installer , then start a new Claude Code session. You get:

- **A line above the chat box** with a coloured dot and the live state, such as `Spine · Building 62% · tests · 3m left`,
  and whether this session's build is being watched.
- **A panel** (click the line, or type `/spine-panel`): status card and progress bar, the steps, the first error, known
  fixes, and buttons to run affected checks, open the full window or export the chat. None of this calls an AI model.
- **The MCP server `spine` and a skill** that teaches Claude to use it, so Claude can wait for the first error instead of
  reading logs or polling.

| Tool | Gives |
| --- | --- |
| `build_status` | step, percent, ETA, step times, stalls |
| `wait_for_first_error` | returns as soon as there is an error, a stall or a finished run |
| `latest_failure` | the last failure, why, what to do, the lines around it |
| `run_errors` | every error and warning of the run |
| `slow_spots` | what is slow now, usual step times, the last slow report |
| `runs_history` | the last ten runs |
| `watch_status` / `watch_log` | whether your build is being followed, and follow its log |
| `affected_plan` | which checks the changed files need |
| `remember_fix` | note what fixed the last failure |

**Uses less of your AI plan:** Claude is woken when a run fails or ends instead of watching it; errors arrive as a short
digest; Spine remembers what fixed an error and says so when it returns; and `python check.py affected` reruns only what
your changes need (rules in `.spine.json`).

**Resume instead of restarting:** `python check.py resume` picks up the last failed or cut-off run: failed tests first,
and build scripts skip finished steps (see `examples/build.ps1`).

**The window** shows its version, lists the Claude sessions running now, can stay on top, and "Pop out" opens a second
one beside it to watch another build.

**Export a chat:** type `/spine-export` in Claude Code to save the conversation as a text file for another reviewer. Ask
for the files too and they are saved as a separate zip. Nothing is uploaded.

For another MCP client, add `spine.exe --mcp` as a stdio server and give it `skill/spine/SKILL.md` as instructions.

The server runs no commands; the only things it writes are Spine's own watch list and fix notes. Because the client may be someone else's service, it removes paths, file and test names,
tokens, e-mail addresses, your user name, your `hide_words` and quoted source lines before answering. This is pattern
matching, so treat it as a safety net, not a guarantee.

Plain HTTP works too: `GET http://127.0.0.1:8765/help` (or the port in the `port` file). HTTP answers are not scrubbed
beyond your user name, and only your own PC can reach them.

## Build it yourself

```powershell
cargo build --release
```

## Good to know

- Windows only.
- Logs and history stay in `%LOCALAPPDATA%\Spine`. Your Windows user name is hidden in what is shown and saved.
- Reaching it from another machine is not supported: it only listens on your own PC.

## Licence

Copyright (c) 2026 Red CodeK and na7mur. **All rights reserved.** The source is public to read, not open source. You may use the
official release for yourself. Copying, changing, redistributing or rebuilding it needs written permission, and using
this code or its documentation to train AI models, or to have an AI reproduce it, is not permitted. See
[LICENSE](LICENSE). To ask for permission, open an issue. Security problems: see
[SECURITY.md](SECURITY.md).
