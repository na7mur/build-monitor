# Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
"""MCP hook for AI tools: stdio only; it runs nothing and writes only Spine's own watch list and fix notes, everything scrubbed before it leaves this program.

Add to an AI tool as the command:  python <this file>
It asks the running monitor on 127.0.0.1 and never opens a network port of its own.  Because the tool on the other
end may be an outside or free AI, it gives the shape of a failure (step, kind of error, messages) and not the
project: no user name, folders, file or test names, project names, tokens or source lines.
"""
from __future__ import annotations

import json
import os
import re
import sys
import time

SECRETS = re.compile(r"(?i)(gh[pousr]_\w{20,}|github_pat_\w{20,}|sk-[\w-]{16,}|AKIA[0-9A-Z]{16}|"
                     r"xox[abprs]-[\w-]{10,}|eyJ[\w-]{10,}\.[\w-]{10,}\.[\w-]+|"
                     r"(?<=token=)\S+|(?<=key=)\S+|(?<=password=)\S+)")
URLS = re.compile(r"(?i)\b(?:https?|wss?|ftp|file)://\S+")
EMAILS = re.compile(r"[\w.+-]+@[\w-]+\.[\w.]+")
# Windows, UNC and unix paths, also with doubled backslashes; spaces inside folder names are swallowed too.
PATHS = re.compile(r"(?:%\w+%|[A-Za-z]:|\\\\)[\\/]+[^\"'<>|\r\n]*|(?<![\w.])/(?:home|Users)/\S+|"
                   r"(?:[\w.-]+[\\/]+){1,}[\w.-]+")
FILES = re.compile(r"\b[\w.-]+\.(?:py|rs|ps1|pyd|dll|exe|toml|json|iss|spec|md|log|txt|zip|ico)\b(?::\d+)*", re.I)
TESTS = re.compile(r"\btest_\w+(?:\[[^\]]*\])?|\btests\.\w+")


def hidden_words() -> list[str]:
    """Your own project or company names, from "hide_words" in config.json: never sent to the AI tool."""
    data = os.environ.get("SPINE_DATA") or os.path.join(os.environ.get("LOCALAPPDATA", ""), "Spine")
    try:
        with open(os.path.join(data, "config.json"), encoding="utf-8-sig") as f:
            return [w for w in json.load(f).get("hide_words", []) if isinstance(w, str) and len(w) > 2]
    except (OSError, ValueError, AttributeError):
        return []


def scrub(text: str) -> str:
    text = SECRETS.sub("<secret>", text)
    text = URLS.sub("<url>", text)
    text = EMAILS.sub("<email>", text)
    text = PATHS.sub("<path>", text)
    text = FILES.sub("<file>", text)
    text = TESTS.sub("<test>", text)
    for word in hidden_words():
        text = re.sub(rf"\b\w*{re.escape(word)}\w*", "<name>", text, flags=re.I)
    for name in {os.environ.get("USERNAME", ""), os.path.basename(os.environ.get("USERPROFILE", ""))}:
        if len(name) > 2:
            text = re.sub(re.escape(name), "<user>", text, flags=re.I)
    return text


def error_lines(lines: list[str]) -> list[str]:
    """Only the messages: a traceback also quotes source code, which must not go out."""
    keep = re.compile(r"^(E\s+\w*(Error|Exception|Failure)\b|E\s+assert\b|\w*(Error|Exception)\b:|error(\[E\d+\])?:|"
                      r"FAILED |FAIL  |PyInstaller failed|"
                      r"\d+ (passed|failed)\b|test result:|npm ERR!|[^\s].*: (fatal )?error\b)")
    out = []
    for line in lines:
        if keep.search(line):
            # An assert shows the project's own values; its first words are enough.
            out.append(scrub("E assert failed" if re.match(r"E\s+assert\b", line) else line.split(": [{")[0])[:200])
    return out[:12]


def ask(path: str):
    import check  # beside this file
    try:
        check.ensure_running()
    except SystemExit:
        raise OSError("not running")
    return check.ask(path)


def scrub_all(value):
    """Every string a tool is about to return, keys too: step names and command labels carry project text."""
    if isinstance(value, str):
        return scrub(value)
    if isinstance(value, dict):
        return {scrub(k): scrub_all(v) for k, v in value.items()}
    if isinstance(value, list):
        return [scrub_all(v) for v in value]
    return value


QUOTED_SOURCE = re.compile(r"^(\s{4,}|>\s|\s*\d*\s*\|)")


def context(lines: list[str]) -> list[str]:
    """The lines around an error, scrubbed, without the source code that tracebacks and compilers quote."""
    out = []
    for line in lines:
        if not QUOTED_SOURCE.match(line):
            out.append(scrub("E assert failed" if re.match(r"E\s+assert\b", line) else line.split(": [{")[0])[:200])
    return out[:15]


def build_status() -> dict:
    view = ask("/view")
    run = view["run"]
    if not run:
        return {"run": None, "hint": "Nothing has run. Wrap a command: python check.py run --in <folder> -- <command>"}
    data = {k: run.get(k) for k in ("state", "kind", "step", "elapsed", "percent", "left", "quiet_for", "no_estimate")}
    if run.get("finish"):
        data["finishes_at"] = time.strftime("%H:%M:%S", time.localtime(run["finish"]))
    data["now"] = run.get("sub_label")
    data["tests"] = run.get("tests")
    data["steps"] = [{k: s.get(k) for k in ("name", "state", "seconds", "usual")} for s in run.get("steps", [])]
    data["errors_so_far"] = sum(i.get("severity") == "error" for i in view.get("incidents", []))
    data["alerts"] = [f"{a['text']} Cause: {a['cause']}" for a in view.get("alerts", [])]
    return data


def failure(found: dict) -> dict:
    """A digest: why, what to do, a few de-duplicated lines, and the fix noted last time."""
    import check
    out = {"step": found.get("step"), "kind": found.get("category"), "why": found.get("reason", ""),
           "next": found.get("next", ""), "lines": check.digest(context(found.get("lines", [])), 900)}
    fix = check.fixes().get(check.signature(out["why"]), {}).get("fix")
    if fix:
        out["known_fix"] = fix
    elif found.get("severity") == "error":
        check.seen_failure(out["why"])
    return out


def remember_fix(note: str = "") -> dict:
    import check
    return {"saved": check.remember_fix(note)}


def affected_plan(folder: str = "") -> dict:
    """Which commands cover the changed files.  It only lists them: run `check.py affected` to run them."""
    import check
    if not folder or not os.path.isdir(folder):
        return {"error": "Give the project folder."}
    try:
        return check.plan(folder)
    except SystemExit as e:
        return {"error": str(e)}


def latest_failure() -> dict:
    found = ask("/errors/latest").get("error")
    return failure(found) if found else {"error": None}


def run_errors() -> dict:
    """Every problem of the current or last run, warnings too."""
    view = ask("/view")
    run = view.get("run") or {}
    out = {"state": run.get("state"), "problems": [dict(failure(i), severity=i.get("severity"))
                                                   for i in view.get("incidents", [])]}
    if run.get("diagnosis"):
        d = run["diagnosis"]
        out["diagnosis"] = {"step": d["step"], "why": d["why"], "next": d["next"], "around": context(d["lines"])}
    return out


def slow_spots() -> dict:
    data = ask("/slow")
    return {"now": [f"{a['text']} Cause: {a['cause']}" for a in data.get("now", [])],
            "this_run": data.get("this_run", []),
            "usual_seconds_of_biggest_steps": data.get("biggest_steps_usual_seconds"),
            "last_report": data.get("last_report", "").splitlines()}


def runs_history() -> dict:
    return {"runs": [{k: r.get(k) for k in ("state", "kind", "step", "started", "elapsed")} for r in ask("/runs")[:10]]}


def wait_for_first_error(minutes: float = 4) -> dict:
    """Returns as soon as something needs attention: an error, a stall or the end of a run."""
    def look():
        view = ask("/view")
        run = view.get("run") or {}
        errors = [i for i in view.get("incidents", []) if i.get("severity") == "error"]
        stalls = {a["kind"] for a in view.get("alerts", []) if a["kind"] in ("hung", "slow", "ram")}
        running = {r["id"] for r in ask("/runs") if r["state"] == "running"}
        return run.get("state"), errors, stalls, running, (ask("/errors/latest").get("error") or {})

    state, errors, stalls, running, latest = look()
    if state == "running" and errors:                 # it already failed: do not wait for a second error
        return {"woke": "error", **failure(errors[0])}
    end = time.time() + max(0.0, min(float(minutes), 9.0)) * 60
    while time.time() < end:
        time.sleep(2)
        _, _, new_stalls, new_running, newest = look()
        if newest.get("id") != latest.get("id"):
            return {"woke": "error", **failure(newest)}
        if running - new_running:
            return {"woke": "run ended", **build_status()}
        if new_stalls - stalls:
            return {"woke": "stall", **build_status()}
        running |= new_running
    return {"woke": "nothing new", **build_status()}


def data_folder() -> str:
    return os.environ.get("SPINE_DATA") or os.path.join(os.environ.get("LOCALAPPDATA", ""), "Spine")


def watched() -> list[str]:
    try:
        with open(os.path.join(data_folder(), "watch.txt"), encoding="utf-8-sig") as f:
            return [line.strip() for line in f if line.strip()]
    except OSError:
        return []


def watch_log(path: str = "") -> dict:
    """Adds one log file to what Spine follows: the only thing this server can change, and only Spine's own list."""
    full = os.path.abspath(path)
    if not path or os.path.splitext(full)[1].lower() not in (".log", ".err", ".out"):
        return {"watching": False, "why": "Give the path of a .log, .err or .out file the build writes to."}
    if full not in watched():
        os.makedirs(data_folder(), exist_ok=True)
        with open(os.path.join(data_folder(), "watch.txt"), "a", encoding="utf-8") as f:
            f.write(full + "\n")
    return {"watching": True, "note": "The file may appear later. Spine picks it up within a few seconds."}


def watch_status() -> dict:
    """What Spine is following right now."""
    runs = ask("/runs")
    return {"running_now": [{k: r.get(k) for k in ("kind", "step", "elapsed")} for r in runs if r["state"] == "running"],
            "logs_added": len(watched()),
            "hint": "If your build is not in running_now, wrap it with check.py run, or call watch_log with its log file."}


MINUTES = {"minutes": {"type": "number", "description": "How long to wait at most (default 4, up to 9)."}}
TOOLS = {"build_status": (build_status, "Where the current or last build is: state, step, percent, ETA, step times, stalls."),
         "wait_for_first_error": (wait_for_first_error, "Blocks until the first error, a stall or the end of a run. "
                                  "Use this instead of polling.", MINUTES),
         "latest_failure": (latest_failure, "The last failure: step, plain reason, what to do, the lines around it."),
         "run_errors": (run_errors, "Every error and warning of the current or last run."),
         "slow_spots": (slow_spots, "What is slow or stuck now, the usual step times and the last slow report."),
         "runs_history": (runs_history, "The last ten runs: how each ended and how long it took."),
         "remember_fix": (remember_fix, "After fixing a failure, note in one line what fixed it. Spine shows it next time.",
                          {"note": {"type": "string", "description": "What fixed it, one line."}}),
         "affected_plan": (affected_plan, "Which checks the changed files need, instead of the whole build.",
                           {"folder": {"type": "string", "description": "The project folder (a git repository)."}}),
         "watch_status": (watch_status, "Whether Spine is following the build you are running."),
         "watch_log": (watch_log, "Makes Spine follow a log file your build writes, when it is not wrapped with check.py.",
                       {"path": {"type": "string", "description": "Full path of the .log, .err or .out file."}})}


def handle(message: dict):
    method, params = message.get("method"), message.get("params") or {}
    if method == "initialize":
        return {"protocolVersion": params.get("protocolVersion", "2024-11-05"), "capabilities": {"tools": {}},
                "serverInfo": {"name": "spine", "version": "0.4.1"}}
    if method == "ping":
        return {}
    if method == "tools/list":
        return {"tools": [{"name": n, "description": tool[1],
                           "inputSchema": {"type": "object", "properties": tool[2] if len(tool) > 2 else {}},
                           "annotations": {"readOnlyHint": n not in ("watch_log", "remember_fix")}} for n, tool in TOOLS.items()]}
    if method == "tools/call":
        tool = TOOLS.get(params.get("name"))
        if not tool:
            return {"content": [{"type": "text", "text": "No such tool."}], "isError": True}
        try:
            given = params.get("arguments") or {}
            allowed = tool[2] if len(tool) > 2 else {}
            text = json.dumps(scrub_all(tool[0](**{k: v for k, v in given.items() if k in allowed})))
        except (OSError, ValueError, KeyError, TypeError):
            return {"content": [{"type": "text", "text": "The build monitor is not running."}], "isError": True}
        return {"content": [{"type": "text", "text": text}]}
    return None


def main():
    for line in sys.stdin:
        try:
            message = json.loads(line)
        except ValueError:
            continue
        if "id" not in message:
            continue
        result = handle(message)
        answer = {"jsonrpc": "2.0", "id": message["id"]}
        if result is None:
            answer["error"] = {"code": -32601, "message": "not supported"}
        else:
            answer["result"] = result
        print(json.dumps(answer), flush=True)


if __name__ == "__main__":
    main()
