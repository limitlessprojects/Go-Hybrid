"""Offline failure-propagation and scratch-isolation checks for the workload runner."""
import csv
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import time
import unittest


ROOT = Path(__file__).resolve().parents[1]


class WorkloadRunTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="hybrid-workload-run-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.workloads = self.root / "benchmarks/workloads"
        for directory in ("go", "rust", "hy"):
            (self.workloads / directory).mkdir(parents=True)
        (self.root / "runtime/go").mkdir(parents=True)
        (self.root / "runtime/go/runtime.go").write_text("package main\n")
        (self.workloads / "go/main.go").write_text("package main\n")

        # Safely reproduce old versions' fixed /tmp outputs without changing
        # host-wide files. Per-run directories use the isolated TMPDIR below.
        script = (ROOT / "benchmarks/workloads/run.sh").read_text()
        for name in ("gowl", "wl-go", "wl-hy-load", "wl-hy-alloc"):
            script = script.replace("/tmp/" + name, str(self.root / name))
        self.runner = self.workloads / "run.sh"
        self.runner.write_text(script)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.scratch = self.root / "temporary files"
        self.scratch.mkdir()
        stub = "#!" + sys.executable + "\n" + '''
import os
from pathlib import Path
import sys
import time

tool = Path(sys.argv[0]).name
args = sys.argv[1:]
stage = tool
if tool == "hyb":
    stage += " " + args[0] + " " + Path(args[1]).stem
with open(os.environ["TRACE"], "a") as trace:
    trace.write(stage + "\\n")
if stage == os.environ.get("FAIL_STAGE"):
    sys.exit(17)
if tool == "go":
    if os.environ.get("GO_READY"):
        marker = Path("first-builder-input")
        marker.write_text("keep this input")
        Path(os.environ["GO_READY"]).touch()
        deadline = time.monotonic() + 15
        while not Path(os.environ["GO_RELEASE"]).exists():
            if time.monotonic() > deadline:
                sys.exit(24)
            time.sleep(0.01)
        if not marker.exists():
            sys.exit(23)
    output = Path(args[args.index("-o") + 1])
elif tool == "cargo":
    output = Path("target/release/workloads")
elif tool == "hyb" and args[0] == "build":
    output = Path(args[args.index("-o") + 1])
else:
    sys.exit(0)
output.parent.mkdir(parents=True, exist_ok=True)
output.write_text("#!/bin/sh\\nprintf '%s\\\\n' 'run " + output.name + "' >> \\\"$TRACE\\\"\\n")
rows = {
    "wl-go": [
        "load p50=10ns p99=20ns mean=12.5ns n=100",
        "alloc p50=30ns p99=40ns mean=32.0ns n=32",
    ],
    "workloads": [
        "alloc p50=31ns p99=41ns mean=33.0ns n=32",
        "load p50=11ns p99=21ns mean=13.0ns n=100",
    ],
    "wl-hy-load": ["load p50=12ns p99=22ns mean=1.4e+01ns n=100"],
    "wl-hy-alloc": ["alloc p50=32ns p99=42ns mean=34ns n=32"],
}[output.name]
if output.name == "wl-hy-alloc":
    if os.environ.get("METRIC_CASE") == "missing":
        rows = []
    elif os.environ.get("METRIC_CASE") == "duplicate":
        rows = rows * 2
with output.open("a") as script:
    for row in rows:
        script.write("printf '%s\\\\n' '" + row + "'\\n")
output.chmod(0o755)
'''
        for tool in ("go", "cargo", "hyb"):
            path = self.bin / tool
            path.write_text(stub)
            path.chmod(0o755)
        self.trace = self.root / "trace"

    def triplet_env(self, failure="", metric_case=""):
        return {
            "PATH": str(self.bin) + os.pathsep + os.defpath,
            "HOME": str(self.root / "home"),
            "HYB": str(self.bin / "hyb"),
            "TRACE": str(self.trace),
            "FAIL_STAGE": failure,
            "METRIC_CASE": metric_case,
            "TMPDIR": str(self.scratch),
        }

    def run_triplet(self, failure="", output=None, metric_case=""):
        result = subprocess.run(
            ["bash", str(self.runner), *([str(output)] if output is not None else [])],
            env=self.triplet_env(failure, metric_case), cwd=self.root,
            capture_output=True, text=True, timeout=10,
        )
        trace = self.trace.read_text().splitlines()
        return result, trace

    def test_success_runs_both_hybrid_workloads(self):
        result, trace = self.run_triplet()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("run wl-hy-load", trace)
        self.assertIn("run wl-hy-alloc", trace)

    def test_csv_contains_all_six_metrics_with_original_values(self):
        output = self.root / "workload results.csv"
        result, _ = self.run_triplet(output=output)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        with output.open(newline="") as stream:
            rows = list(csv.reader(stream))
        self.assertEqual(rows, [
            ["lang", "workload", "p50_ns", "p99_ns", "mean_ns", "n"],
            ["go", "load", "10", "20", "12.5", "100"],
            ["go", "alloc", "30", "40", "32.0", "32"],
            ["rust", "alloc", "31", "41", "33.0", "32"],
            ["rust", "load", "11", "21", "13.0", "100"],
            ["hybrid", "load", "12", "22", "1.4e+01", "100"],
            ["hybrid", "alloc", "32", "42", "34", "32"],
        ])
        self.assertIn("alloc p50=32ns p99=42ns mean=34ns n=32", result.stdout)

    def test_invalid_csv_metrics_preserve_previous_report(self):
        for case in ("missing", "duplicate"):
            with self.subTest(case=case):
                output = self.root / "metrics.csv"
                output.write_text("previous report\n")
                result, _ = self.run_triplet(output=output, metric_case=case)
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn("hybrid/alloc", result.stderr)
                self.assertEqual(output.read_text(), "previous report\n")

    def test_build_failure_in_csv_mode_preserves_previous_report(self):
        output = self.root / "metrics.csv"
        output.write_text("previous report\n")
        result, trace = self.run_triplet("hyb build load", output=output)
        self.assertEqual(result.returncode, 17, result.stdout + result.stderr)
        self.assertNotIn("hyb build alloc", trace)
        self.assertEqual(output.read_text(), "previous report\n")

    def test_load_build_failure_stops_before_alloc_build(self):
        result, trace = self.run_triplet("hyb build load")
        self.assertEqual(result.returncode, 17, result.stdout + result.stderr)
        self.assertNotIn("run wl-hy-load", trace)
        self.assertNotIn("hyb build alloc", trace)

    def test_alloc_build_failure_is_not_reported_as_success(self):
        result, trace = self.run_triplet("hyb build alloc")
        self.assertEqual(result.returncode, 17, result.stdout + result.stderr)
        self.assertIn("run wl-hy-load", trace)
        self.assertNotIn("run wl-hy-alloc", trace)

    def test_checker_failure_stops_before_building(self):
        result, trace = self.run_triplet("hyb check load")
        self.assertEqual(result.returncode, 17, result.stdout + result.stderr)
        self.assertNotIn("hyb build load", trace)

    def test_go_build_failure_stops_before_rust(self):
        result, trace = self.run_triplet("go")
        self.assertEqual(result.returncode, 17, result.stdout + result.stderr)
        self.assertNotIn("cargo", trace)

    def test_rust_build_failure_stops_before_hybrid(self):
        result, trace = self.run_triplet("cargo")
        self.assertEqual(result.returncode, 17, result.stdout + result.stderr)
        self.assertNotIn("hyb check load", trace)

    def test_preexisting_scratch_data_is_not_deleted_or_overwritten(self):
        existing = self.root / "gowl/user-data"
        existing.parent.mkdir()
        existing.write_text("preserve this directory")
        previous = self.root / "wl-go"
        previous.write_text("preserve this file")
        result, _ = self.run_triplet()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(existing.exists(), "runner deleted preexisting scratch data")
        self.assertEqual(existing.read_text(), "preserve this directory")
        self.assertEqual(previous.read_text(), "preserve this file")

    def test_scratch_outputs_are_cleaned_after_success_or_failure(self):
        for failure in ("", "hyb build load", "go"):
            with self.subTest(failure=failure):
                result, _ = self.run_triplet(failure)
                self.assertEqual(result.returncode, 17 if failure else 0)
                self.assertEqual(list(self.scratch.iterdir()), [])
                for name in ("gowl", "wl-go", "wl-hy-load", "wl-hy-alloc"):
                    self.assertFalse((self.root / name).exists(), name)

    def test_overlapping_runs_keep_the_first_build_workspace(self):
        ready = self.root / "go-ready"
        release = self.root / "go-release"
        first_env = self.triplet_env()
        first_env.update(GO_READY=str(ready), GO_RELEASE=str(release))
        first = subprocess.Popen(
            ["bash", str(self.runner)], env=first_env, cwd=self.root,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        try:
            deadline = time.monotonic() + 5
            while (not ready.exists() and first.poll() is None
                   and time.monotonic() < deadline):
                time.sleep(0.01)
            self.assertTrue(ready.exists(), "first Go builder did not reach its barrier")
            second, _ = self.run_triplet()
            self.assertEqual(second.returncode, 0, second.stdout + second.stderr)
        finally:
            release.touch()
            try:
                stdout, stderr = first.communicate(timeout=10)
            except subprocess.TimeoutExpired:
                first.kill()
                first.communicate()
                raise
        self.assertEqual(first.returncode, 0, stdout + stderr)


if __name__ == "__main__":
    unittest.main()
