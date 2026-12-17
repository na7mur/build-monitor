# Changelog

Every version has its own release on the Releases page. Newest first.

## 0.7.1 (2026-12-17)
- A banner at the top of every Spine window says which Claude session or task it is watching and what the job is, in plain words ("Spine · Build"), not the raw command. The command stays in the Details tab.
- The window title and header no longer repeat the name.
- The checks that guard against false passes now say "pytest is not installed" when it is missing, instead of failing confusingly.
- Small fixes: banner text stays readable on any task colour, and the history arrows are clickable over their whole area.
- Updating from 0.7.0 keeps the Claude connector working (tested again with the release installer).

## 0.7.0 (2026-12-17)
- A small window opens for each task Claude is working on, each in its own colour, with one bar for everything and a bar per task. To turn the windows off, put `{"auto_windows": false}` in `%LOCALAPPDATA%\Spine\config.json`.
- Updates now ask before installing. (0.6.1 and older install by themselves, as before.)
- Updating no longer breaks the Claude connector.
- A log marked "Ended" is followed again when it grows.
- Spine comes back after a crash while one of its windows is open, and keeps its to-do lists.
- The Free RAM button is gone.

## 0.6.1 (2026-12-17)
- The version number shows at the top of the window; a Start button appears when Spine is stopped, and Web starts Spine first.
- A list of Claude sessions to pick from, Pop out, and On top.
- Resume a build that was cut off.

## 0.5.1 (2026-12-16)
- One Install button: Spine starts with Windows, keeps itself up to date and connects itself to Claude.
- Ordinary chats in the Claude desktop app can ask Spine about your builds. The connector is built in: no Python needed for it.
- One plain installer, with publisher details, to cut down antivirus false alarms.
- Fixes: no ghost edge on the window, hand cursor and hover highlight, never two monitors at once, installs over a running copy.

## 0.5.0 (2026-12-16)
- Spine has its own small window instead of a browser tab, with tabs for errors, details and slow spots, past runs and copy.
- New installer: the logo's five bars are the progress bar. It closes a running Spine by itself.
- Overall progress: one bar for Claude's to-do list, with time left.

## 0.4.1 (2026-12-16)
- Same features as 0.4.0, with the installer and release notes fixed.

## 0.4.0 (2026-12-16)
First public version: live window with the current step, time left, first error and slow or stuck steps; Claude Code connector, skill and status line; wake on error or finish; `/spine-export`; self-updating installed copies.
