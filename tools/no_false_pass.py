# Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
"""End to end: real commands through check.py into a real Spine, and what each one is reported as.

  python tools/no_false_pass.py [path to spine.exe]     (needs pytest; uses its own port and data folder)
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PY = sys.executable
PORT = "8791"
work = Path(tempfile.mkdtemp(prefix="spine-e2e-"))
env = dict(os.environ, SPINE_PORT=PORT, SPINE_DATA=str(work / "data"))
env.pop("SPINE_DEMO", None)
project = work / "project"
project.mkdir()


def ask(path):
    with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(f"http://127.0.0.1:{PORT}{path}", timeout=10) as r:
        return json.load(r)


def put(name, text):
    (project / name).write_text(text, "utf-8")
    return name


def states():
    return {r["id"].split("-check-")[-1]: r["state"] for r in ask("/runs")}


def run(label, command, state, code):
    before = {r["id"] for r in ask("/runs")}
    done = subprocess.run([PY, str(ROOT / "check.py"), "run", "--in", str(project), "--name", label, "--", *command],
                          env=env, capture_output=True, text=True, timeout=180)
    seen = ""
    for _ in range(30):
        new = [r for r in ask("/runs") if r["id"] not in before]
        if new and new[0]["state"] != "running":
            seen = new[0]["state"]
            break
        time.sleep(0.5)
    ok = seen == state and done.returncode == code
    print(f"{'ok  ' if ok else 'FAIL'} {label}: state={seen or 'missing'} (want {state}), exit={done.returncode} (want {code})")
    if not ok:
        print(done.stdout[-900:], done.stderr[-900:])
    return ok


def script(name, body):
    return [PY, put(name, body)]


def swallow(name, test):
    """A build script that runs pytest and loses its exit code."""
    return script(name, f"import subprocess,sys\nsubprocess.run([sys.executable,'-m','pytest','{test}'])\n")


def main():
    try:
        import pytest  # noqa: F401
    except ImportError:
        sys.exit("pytest is not installed for this Python: run this with one that has it.")
    exe = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target" / "release" / "spine.exe")
    server = subprocess.Popen([exe, "--background", "--quiet"], env=env)
    results = []
    try:
        for _ in range(40):
            time.sleep(0.25)
            try:
                if ask("/health")["app"] == "spine":
                    break
            except OSError:
                pass
        put("test_good.py", "def test_a():\n    pass\n\ndef test_b():\n    pass\n")
        put("test_bad.py", "def test_a():\n    assert 0\n")
        put("test_quit.py", "import os\ndef test_a():\n    pass\ndef test_b():\n    os._exit(0)\n")
        put("test_empty.py", "")
        pytest = [PY, "-m", "pytest", "-p", "no:cacheprovider"]
        results += [
            run("done-then-fails", script("a.py", "print('Done: all good'); print('5 passed in 1s'); raise SystemExit(1)"), "stopped", 1),
            run("last-error-no-newline", script("b.py", "import sys; sys.stderr.write('error: boom'); sys.exit(1)"), "stopped", 1),
            run("instant", script("c.py", "print('hi')"), "passed", 0),
            run("good-tests", pytest + ["test_good.py"], "passed", 0),
            run("good-tests-quiet", pytest + ["-q", "test_good.py"], "passed", 0),
            run("good-unittest", script("d.py", "import sys; sys.stderr.write('Ran 3 tests in 0.1s\\n\\nOK\\n')"), "passed", 0),
            run("failing-test", pytest + ["test_bad.py"], "stopped", 1),
            run("nothing-collected", pytest + ["test_empty.py"], "stopped", 1),
            run("swallowed-failure", swallow("e.py", "test_bad.py"), "unsure", 2),
            run("swallowed-nothing", swallow("f.py", "test_empty.py"), "unsure", 2),
            run("test-quits-process", pytest + ["test_quit.py"], "unsure", 2),
            run("fewer-than-collected", script("g.py", "print('collected 5 items'); print('3 passed in 1s')"), "unsure", 2),
            run("rust-zero-tests", script("h.py", "print('running 0 tests'); print('test result: ok. 0 passed; 0 failed; 0 ignored')"), "unsure", 2),
            run("rust-quit-early", script("i.py", "print('running 4 tests')"), "unsure", 2),
        ]
        put("test_skip.py", "import pytest\n@pytest.mark.skip\ndef test_a():\n    pass\n")

        def crash(name, flag):
            """A build script whose pytest dies part way and whose exit code is dropped."""
            return script(name, "import subprocess,sys\nsubprocess.run([sys.executable,'-m','pytest',"
                                f"'-p','no:cacheprovider','{flag}','test_quit.py'])\n")
        results += [
            run("all-skipped", pytest + ["test_skip.py"], "unsure", 2),
            run("swallowed-crash-verbose", crash("m.py", "-v"), "unsure", 2),
            run("swallowed-crash-quiet", crash("n.py", "-q"), "unsure", 2),
            run("version-flag-elsewhere", [PY, put("o.py", "print('no tests here')"), "&&", "pytest", "-h"], "passed", 0),
            run("swallowed-compile-error", script("q.py", "print('error[E0308]: mismatched types')"), "unsure", 2),
            run("second-session-dies", script("r.py", "import subprocess,sys\n"
                "for a in (['-q', 'test_good.py'], ['test_quit.py']):\n"
                "    subprocess.run([sys.executable, '-m', 'pytest', '-p', 'no:cacheprovider', *a])\n"), "unsure", 2),
            run("error-only-summary", script("p.py", "print('1 error in 0.10s'); print('Done: fine')"), "unsure", 2),
        ]
        # A partial `affected` run: one changed file has a rule, the other has none.
        partial = work / "partial"
        partial.mkdir()
        (partial / ".spine.json").write_text(json.dumps({"rules": [{"changed": "a.txt", "run": "echo ok"}]}), "utf-8")
        subprocess.run(["git", "init", "-q", str(partial)], check=True)
        subprocess.run(["git", "-C", str(partial), "add", ".spine.json"], check=True)
        subprocess.run(["git", "-C", str(partial), "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"],
                       check=True)
        for name in ("a.txt", "b.txt"):
            (partial / name).write_text("x", "utf-8")
        for step in (["trust"], ["affected"], ["resume"]):
            before = {r["id"] for r in ask("/runs")}
            done = subprocess.run([PY, str(ROOT / "check.py"), *step, "--in", str(partial)], env=env,
                                  capture_output=True, text=True, timeout=180)
            if step == ["trust"]:
                continue
            seen = ""
            for _ in range(30):
                new = [r for r in ask("/runs") if r["id"] not in before]
                if new and new[0]["state"] != "running":
                    seen = new[0]["state"]
                    break
                time.sleep(0.5)
            ok = seen == "unsure" and done.returncode == 2
            results.append(ok)
            print(f"{'ok  ' if ok else 'FAIL'} partial-{step[0]}: state={seen or 'missing'}, exit={done.returncode}")
        # A killed wrapper whose process number now belongs to a newer process.
        reused = work / "data" / "runs" / "check-20260101-000000-00000000000000ff.log"
        reused.write_text("", "utf-8")
        time.sleep(4)
        other = subprocess.Popen([PY, "-c", "import time; time.sleep(60)"])
        reused.write_text(f"[check] run: reused\n[check] pid {other.pid}\n[check] receipt\nworking\n", "utf-8")
        seen = "missing"
        for _ in range(30):
            time.sleep(1)
            found = [r for r in ask("/runs") if r["id"].endswith("00000000000000ff")]
            if found:
                seen = found[0]["state"]
                if seen != "running":
                    break
        other.kill()
        results.append(seen == "ended")
        print(f"{'ok  ' if seen == 'ended' else 'FAIL'} reused-pid: state={seen} (want ended)")
        xdist = subprocess.run([PY, "-c", "import xdist"], capture_output=True).returncode == 0
        if xdist:
            results.append(run("good-tests-xdist", pytest + ["-n", "2", "test_good.py"], "passed", 0))
            results.append(run("failing-test-xdist", pytest + ["-n", "2", "test_bad.py"], "stopped", 1))
        else:
            print("skip xdist: not installed for", PY)
        # The wrapper is killed while the command runs on and has already printed a pass.
        before = {r["id"] for r in ask("/runs")}
        body = "import time; print('5 passed in 1s', flush=True); time.sleep(25)"
        wrapper = subprocess.Popen([PY, str(ROOT / "check.py"), "run", "--in", str(project), "--name", "killed", "--",
                                    PY, put("k.py", body)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(3)
        wrapper.kill()
        seen = "missing"
        for _ in range(60):
            time.sleep(1)
            new = [r for r in ask("/runs") if r["id"] not in before]
            if new:
                seen = new[0]["state"]
                if seen != "running":
                    break
        results.append(seen == "ended")
        print(f"{'ok  ' if seen == 'ended' else 'FAIL'} killed-wrapper: state={seen} (want ended)")
        # A monitor that starts late must still read the receipt, not the words.
        server.kill()
        server.wait()
        done = subprocess.run([PY, str(ROOT / "check.py"), "run", "--in", str(project), "--name", "offline", "--",
                               PY, put("l.py", "print('Done: fine'); raise SystemExit(3)")], env=dict(env, SPINE_EXE=exe),
                              capture_output=True, text=True, timeout=180)
        ok = done.returncode == 1 and any(r["state"] == "stopped" and r["id"].endswith(sorted(p.stem for p in (work / "data" / "runs").glob("check-*.log"))[-1]) for r in ask("/runs"))
        results.append(ok)
        print(f"{'ok  ' if ok else 'FAIL'} started-by-check: exit={done.returncode}")
        # Only Spine's own clients may change anything.
        def post(headers):
            request = urllib.request.Request(f"http://127.0.0.1:{PORT}/session?d=%7B%22s%22%3A%22e2e%22%7D",
                                             method="POST", headers=headers)
            try:
                with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(request, timeout=10) as reply:
                    return reply.status
            except urllib.error.HTTPError as refused:
                return refused.code
        ok = post({"X-Monitor": "1"}) == 200 and post({"X-Monitor": "1", "Origin": "http://example.com"}) != 200
        results.append(ok)
        print(f"{'ok  ' if ok else 'FAIL'} own clients only")
        history = (work / "data" / "check-runs.log").read_text("utf-8", "replace")
        recorded = history.count("PASSED task") >= 3
        results.append(recorded)
        print(f"{'ok  ' if recorded else 'FAIL'} short runs are in the history")
    finally:
        subprocess.run([exe, "--stop"], env=env, capture_output=True)
        server.kill()
        time.sleep(1)
        shutil.rmtree(work, ignore_errors=True)
    print(f"{sum(results)}/{len(results)} passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
