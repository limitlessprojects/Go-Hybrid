"""Tests for the W-4951 heap-freedom spike.

setUpClass runs the verifier once (two pinned builds, objdump graph,
per-entry verdicts), the independent byte-scan cross-check, and the
corpus measurement harness. The tests then assert the pre-registered
expectations from PREREGISTRATION.md against those artifacts.

Find the pinned Go via $GO, `go` on PATH, or the repo environment
path /home/z/tools/go (tools/env.sh). The suite aborts loudly if the
toolchain is not go1.26.9 linux/amd64: every number in this spike is
a claim about that exact toolchain.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SPIKE = os.path.dirname(HERE)
BUILD = os.path.join(SPIKE, "build")
sys.path.insert(0, SPIKE)

POSITIVES = ["main.FillFixed", "main.ChecksumFixed", "main.MixColumns",
             "main.MatVec4", "main.CopyFixed"]
NEGATIVES = ["main.AppendOne", "main.FormatValue", "main.CallIndirect",
             "main.CallIface", "main.SumRecursive"]


def find_go():
    candidates = [os.environ.get("GO"), shutil.which("go"),
                  "/home/z/tools/go/bin/go"]
    for cand in candidates:
        if not cand:
            continue
        try:
            out = subprocess.run([cand, "version"], check=True,
                                 stdout=subprocess.PIPE,
                                 text=True).stdout
        except (OSError, subprocess.CalledProcessError):
            continue
        if "go1.26.9" in out and "linux/amd64" in out:
            return cand
    raise RuntimeError("pinned Go 1.26.9 linux/amd64 not found "
                       "(tried $GO, PATH, /home/z/tools/go)")


def run(cmd, **kw):
    return subprocess.run(cmd, check=True, stdout=subprocess.PIPE,
                          text=True, **kw).stdout


class SpikeRun(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.go = find_go()
        env = dict(os.environ)
        env["GO"] = cls.go
        cls.verifier_out = run(
            [sys.executable, os.path.join(SPIKE, "verifier.py"),
             "--go", cls.go, "--out", BUILD], env=env)
        with open(os.path.join(BUILD, "verdicts.json")) as fh:
            cls.data = json.load(fh)
        cls.verdicts = {v["entry"]: v for v in cls.data["verdicts"]}
        cls.crosscheck_rc = subprocess.run(
            [sys.executable, os.path.join(SPIKE, "crosscheck.py"),
             "--go", cls.go, "--build", BUILD],
            stdout=subprocess.PIPE, text=True).returncode
        measure = run([os.path.join(BUILD, "corpus")])
        cls.measure = {}
        for line in measure.splitlines():
            m = re.match(r"^(\S.*?)\s+(\d+) allocs/run$", line.strip())
            if m:
                cls.measure[m.group(1)] = int(m.group(2))

    def test_toolchain_pinned(self):
        self.assertIn("go1.26.9", self.data["toolchain"])
        self.assertIn("linux/amd64", self.data["toolchain"])

    def test_rebuild_byte_identical(self):
        self.assertEqual(self.data["binary_sha256"],
                         self.data["rebuild_sha256"])
        self.assertEqual(len(self.data["binary_sha256"]), 64)

    def test_positive_cases_certify(self):
        for entry in POSITIVES:
            self.assertEqual(self.verdicts[entry]["verdict"],
                             "CERTIFIED", entry)

    def test_negative_cases_rejected(self):
        for entry in NEGATIVES:
            self.assertEqual(self.verdicts[entry]["verdict"],
                             "REJECTED", entry)

    def test_append_witness_names_growslice(self):
        w = self.verdicts["main.AppendOne"]["witness"]
        self.assertIn("runtime.growslice", w)
        self.assertIn("runtime.mallocgc", w)

    def test_format_witness_path_to_allocator(self):
        v = self.verdicts["main.FormatValue"]
        self.assertEqual(v["kind"], "allocator reachable")
        self.assertIn("fmt.Sprintf", v["witness"])
        last = v["witness"].split(" -> ")[-1]
        self.assertTrue(last.startswith("runtime.mallocgc"), last)

    def test_indirect_call_witnesses(self):
        for entry in ("main.CallIndirect", "main.CallIface"):
            self.assertEqual(self.verdicts[entry]["kind"],
                             "indirect call edge", entry)

    def test_recursion_witness_includes_cycle(self):
        # Pre-registered witness: the self-call cycle. The run found
        # a second, independent reason (the bounds-check panic path
        # reaches the allocator); both must be reported - see
        # RESULTS.md. This test asserts the cycle is among the
        # reasons, not that it is the only one.
        v = self.verdicts["main.SumRecursive"]
        self.assertEqual(v["verdict"], "REJECTED")
        cycle_reasons = [r for r in v["reasons"]
                         if r["kind"] == "cycle in reachable set"]
        self.assertTrue(cycle_reasons, v["reasons"])
        self.assertIn("main.SumRecursive", cycle_reasons[0]["witness"])

    def test_certified_cases_measure_zero(self):
        names = {"main.FillFixed": "FillFixed",
                 "main.ChecksumFixed": "ChecksumFixed",
                 "main.MixColumns": "MixColumns",
                 "main.MatVec4": "MatVec4",
                 "main.CopyFixed": "CopyFixed"}
        for entry, label in names.items():
            self.assertEqual(self.verdicts[entry]["verdict"],
                             "CERTIFIED", entry)
            self.assertEqual(self.measure[label], 0, label)

    def test_measurement_trap_cases(self):
        # Warm samples that read allocation-free yet must not certify,
        # plus the append case whose two capacity variants straddle 0.
        self.assertEqual(self.measure["AppendOne (room)"], 0)
        self.assertGreaterEqual(self.measure["AppendOne (full)"], 1)
        self.assertGreaterEqual(self.measure["FormatValue"], 1)
        self.assertEqual(self.measure["CallIndirect"], 0)
        self.assertEqual(self.measure["CallIface"], 0)
        self.assertEqual(self.measure["SumRecursive"], 0)
        for entry in ("main.CallIndirect", "main.CallIface",
                      "main.SumRecursive", "main.AppendOne"):
            self.assertEqual(self.verdicts[entry]["verdict"],
                             "REJECTED", entry)

    def test_trusted_symbols_stay_inside_registered_set(self):
        import verifier
        used = set()
        for entry in POSITIVES:
            used.update(self.verdicts[entry]["trusted_used"])
        self.assertTrue(used <= verifier.TRUSTED,
                        f"unregistered trusted symbols used: "
                        f"{used - verifier.TRUSTED}")
        # Criterion B guardrail: positives may lean only on the stack
        # pair and leaf memory helpers, nothing else.
        for sym in used:
            self.assertTrue(
                sym in verifier.TRUSTED_STACK or
                sym in verifier.TRUSTED_LEAF, sym)

    def test_crosscheck_superset_holds(self):
        self.assertEqual(self.crosscheck_rc, 0)


if __name__ == "__main__":
    unittest.main()
