# Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
"""The wrapper's own rules, with no monitor running."""
import json
import os
import re
import tempfile
import unittest
from pathlib import Path

import check
import slowness


class Slowness(unittest.TestCase):
    def setUp(self):
        self.data = Path(tempfile.mkdtemp())

    def run_once(self, n, ms, test_seconds, verify="", code=0):
        log = self.data / f"{n}.log"
        log.write_text(f"[time] build: 0:01\n{test_seconds:.2f}s call     tests/test_a.py::test_x\n", "utf-8")
        return slowness.report(self.data, f"{n:016x}", "key", log, ms, code, verify)

    def test_needs_three_then_names_the_slow_part_then_verifies(self):
        for n in range(1, 4):
            self.assertEqual(self.run_once(n, 3000, 0.5)["status"], "unknown")
        slow = self.run_once(4, 11000, 8.5)
        self.assertEqual(slow["status"], "slow")
        self.assertEqual(slow["top"][0]["signal"], "test")
        self.assertEqual(slow["top"][0]["excess_ms"], 8000)
        self.assertNotIn("test_x", json.dumps(slow))        # names never leave in the report
        fixed = self.run_once(5, 3100, 0.5, verify=f"{4:016x}.1")
        self.assertEqual(fixed["verify"]["result"], "better")

    def test_a_failed_run_is_never_a_baseline(self):
        for n in range(1, 4):
            self.run_once(n, 3000, 0.5, code=1)
        self.assertEqual(self.run_once(4, 3000, 0.5)["n"], 0)

    def test_noise_is_not_slow(self):
        for n, ms in enumerate((3000, 3100, 2900), 1):
            self.run_once(n, ms, 0.5)
        self.assertEqual(self.run_once(4, 3200, 0.5)["status"], "usual")


class Rules(unittest.TestCase):
    def test_project_commands_need_trust_and_again_after_a_change(self):
        check.DATA = Path(tempfile.mkdtemp())
        folder = tempfile.mkdtemp()
        rules = Path(folder, ".spine.json")
        rules.write_text('{"full": "echo one"}', "utf-8")
        self.assertFalse(check.trusted(folder))
        check.trust(folder)
        self.assertTrue(check.trusted(folder))
        rules.write_text('{"full": "echo two"}', "utf-8")
        self.assertFalse(check.trusted(folder))

    def test_tail_reads_only_the_end(self):
        path = Path(tempfile.mkdtemp(), "big.log")
        with open(path, "wb") as f:
            f.write(b"x\n" * 200_000 + b"last\n")
        self.assertEqual(check.tail(path, 2), ["x", "last"])

    def test_local_calls_use_no_proxy(self):
        os.environ["HTTP_PROXY"] = "http://127.0.0.1:1"
        self.assertNotIn("http", [k for h in check.LOCAL.handlers for k in getattr(h, "proxies", {})])


class Doubt(unittest.TestCase):
    def verdict(self, text, command="python build.py", errors=""):
        log = Path(tempfile.mkdtemp(), "run.log")
        log.write_text(text, "utf-8")
        log.with_suffix(".err").write_text(errors, "utf-8")
        return check.doubt(log, command)

    def test_skipped_and_ignored_tests_did_not_run(self):
        self.assertEqual(self.verdict("collected 3 items\n3 skipped in 0.01s\n"), "No tests ran.")
        self.assertEqual(self.verdict("running 2 tests\ntest result: ok. 0 passed; 0 failed; 2 ignored\n"), "No tests ran.")
        self.assertEqual(self.verdict("", errors="Ran 2 tests in 0.1s\n\nOK (skipped=2)\n"), "No tests ran.")
        self.assertEqual(self.verdict("2 passed, 1 skipped in 0.01s\n"), "")
        self.assertEqual(self.verdict("", errors="Ran 2 tests in 0.1s\n\nOK (skipped=1)\n"), "")

    def test_a_session_without_a_result_line(self):
        for text in ("collecting ... collected 2 items\ntest_a.py::test_a PASSED\n",
                     "==== test session starts ====\nplatform win32\n", ".\n", "..F [ 60%]\n",
                     "3 passed in 1s\n..\n"):
            self.assertTrue(self.verdict(text), text)
        self.assertEqual(self.verdict(".. [100%]\n2 passed in 0.01s\n"), "")
        self.assertEqual(self.verdict("running 2 tests\n..\ntest result: ok. 2 passed; 0 failed\n"), "")

    def test_each_session_needs_its_own_result_line(self):
        head = "==== test session starts ====\n"
        self.assertTrue(self.verdict(".. [100%]\n2 passed in 1s\n" + head + "collected 2 items\ntest_a.py .\n"))
        self.assertTrue(self.verdict(head + "collected 2 items\n" + head + "2 passed in 1s\n"))
        self.assertTrue(self.verdict(head + "collected 2 items\n.\n2 passed in 1s\n"))
        self.assertTrue(self.verdict("...\n" + head + "==== 1 passed in 1s ====\n"))
        self.assertEqual(self.verdict(head + head + "==== 1 passed in 1s ====\n" * 2), "")
        self.assertEqual(self.verdict("    + FullyQualifiedErrorId : NativeCommandError\n"), "")
        self.assertEqual(self.verdict("error: expected by this test\n"), "")
        self.assertEqual(self.verdict((head + "collected 1 item\n==== 1 passed in 1s ====\n") * 2), "")

    def test_a_swallowed_tool_failure(self):
        for text in ("error[E0308]: mismatched types\n", "--- FAIL: TestX (0.00s)\n", "Tests:       1 failed, 2 passed\n",
                     "     Summary [   0.1s] 3 tests run: 2 passed, 1 failed, 0 skipped\n", "npm ERR! code 1\n",
                     "make: *** [all] Error 2\n", "CMake Error at x\n", "a.c:3:1: error: boom\n",
                     "error: failed to run custom build command\n", "error: subprocess-exited-with-error\n"):
            self.assertTrue(self.verdict(text), text)
        self.assertEqual(self.verdict("0 errors\nwarning: unused\n"), "")

    def test_listing_is_only_the_tools_own_business(self):
        self.assertTrue(self.verdict("", "python -m pytest tests && git --version"))
        self.assertTrue(self.verdict("ok\n", "pytest tests; tool --list"))
        self.assertEqual(self.verdict("pytest 8.0.0\n", "python -m pytest --version"), "")
        listed = "==== test session starts ====\ncollected 2 items\n==== 2 tests collected in 0.01s ====\n"
        self.assertEqual(self.verdict(listed, "pytest --collect-only"), "")


class Resume(unittest.TestCase):
    def test_no_git_is_not_a_crash(self):
        old = os.environ.get("PATH", "")
        os.environ["PATH"] = ""
        try:
            self.assertEqual(check.tree_state(tempfile.mkdtemp()), "")
        finally:
            os.environ["PATH"] = old

    def test_a_locked_checkpoint_does_not_break_the_run(self):
        check.DATA = Path(tempfile.mkdtemp())
        (check.DATA / "checkpoints.json").mkdir()          # cannot be replaced
        check.save_checkpoint("k", {"exit": 0})
        self.assertEqual(list(check.DATA.glob("*.tmp")), [])


class PlainTitle(unittest.TestCase):
    def test_a_run_is_named_for_its_project_and_job_not_its_command(self):
        root = str(Path(__file__).resolve().parent)
        self.assertEqual(check.plain_title(root, ["bash", "tools/build.sh"]), "Spine \u00b7 Build")
        self.assertEqual(check.plain_title(root, ["python", "-m", "pytest", "-q"]), "Spine \u00b7 Tests")
        self.assertEqual(check.plain_title(root, ["cargo", "clippy"]), "Spine \u00b7 Lint")
        self.assertEqual(check.plain_title(root, ["node", "x.js"]), "Spine \u00b7 Run")
        self.assertEqual(check.plain_title(root, ["a"], "Nightly"), "Nightly")


class Versions(unittest.TestCase):
    def test_every_file_names_the_same_version(self):
        root = Path(__file__).resolve().parent
        read = lambda name: (root / name).read_text("utf-8")
        version = re.search(r'^version = "([^"]+)"', read("Cargo.toml"), re.M)[1]
        build = read("build.rs")
        self.assertEqual(re.findall(r'"(?:File|Product)Version", "([^"]+)"', build), [version] * 2)
        self.assertEqual(re.findall(r"(?:FILE|PRODUCT)VERSION (\d+,\d+,\d+),0", build), [version.replace(".", ",")] * 2)
        self.assertIn(f'#define Version "{version}"', read("installer/spine.iss"))
        self.assertIn(f'version="{version}.0"', read("assets/spine.manifest"))


if __name__ == "__main__":
    unittest.main()
