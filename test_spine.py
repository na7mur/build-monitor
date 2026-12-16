# Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
"""The wrapper's own rules, with no monitor running."""
import json
import os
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


if __name__ == "__main__":
    unittest.main()
