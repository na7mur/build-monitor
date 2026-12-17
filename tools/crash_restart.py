# Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
# Kills the monitor under an open window: it must come back with its to-do list; Stop must be left alone.
# Run from the repository folder after a release build.  Puts a window on the screen for half a minute.
import json, os, subprocess, sys, tempfile, time, urllib.request, urllib.parse
from pathlib import Path
exe = str(Path("target/release/spine.exe").resolve()); PORT = "8794"
work = Path(tempfile.mkdtemp(prefix="spine-crash-"))
env = dict(os.environ, SPINE_PORT=PORT, SPINE_DATA=str(work))
def get(path):
    try:
        with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(f"http://127.0.0.1:{PORT}{path}", timeout=2) as r:
            return json.load(r)
    except OSError:
        return None
svc = subprocess.Popen([exe, "--background", "--quiet"], env=env); time.sleep(2)
q = urllib.parse.quote(json.dumps({"s": "c1", "t": "crash", "steps": [["one", "c"], ["two", "i"]]}))
urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{PORT}/job?d={q}", method="POST", headers={"X-Monitor": "1"}), timeout=5).read()
win = subprocess.Popen([exe, "--window", "--new"], env=env); time.sleep(3)
svc.kill(); svc.wait(); gone = time.time(); back = None
while time.time() - gone < 30:
    time.sleep(1); back = get("/health")
    if back: break
print("ok   " if back else "FAIL ", "restarted after", round(time.time() - gone), "s")
view = get("/view") or {}
print("ok   " if view.get("jobs") and view["jobs"][0]["current"] == "two" else "FAIL ", "to-do list kept")
subprocess.run([exe, "--stop"], env=env); time.sleep(12)
print("ok   " if get("/health") is None else "FAIL ", "Stop stays stopped")
win.kill()
