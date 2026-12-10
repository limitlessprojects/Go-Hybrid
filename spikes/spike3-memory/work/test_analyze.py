#!/usr/bin/env python3
"""Unit tests for spikes/spike3-memory/work/analyze.py."""
import contextlib
import importlib.util
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("analyze.py")
SPEC = importlib.util.spec_from_file_location("spike3_analyze", SCRIPT)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


class Spike3AnalyzeTests(unittest.TestCase):
    def test_computes_medians_and_derived_metrics(self):
        sample = (
            "BenchmarkGoTableCreateRelease-4  1000  20.0 ns/op  0 B/op  0 allocs/op\n"
            "BenchmarkGoTableCreateRelease-4  1000  40.0 ns/op  8 B/op  1 allocs/op\n"
            "BenchmarkGoTableGet-4            1000   5.0 ns/op  0 B/op  0 allocs/op\n"
            "BenchmarkCgoHandleNewDelete-4    1000  90.0 ns/op  8 B/op  1 allocs/op\n"
        )
        with tempfile.TemporaryDirectory() as td:
            f = Path(td) / "bench.out"
            f.write_text(sample, encoding="utf-8")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = MOD.main(str(f))
            out = buf.getvalue()
        self.assertEqual(rc, 0)
        self.assertIn("P1 handle create+release = 30.00 ns/op", out)
        self.assertIn("cgo.Handle create+delete = 90.00 ns/op (3.0x our table)", out)

    def test_zero_baseline_does_not_fabricate_100x_ratio(self):
        sample = (
            "BenchmarkGoTableCreateRelease-4  1000   0.0 ns/op  0 B/op  0 allocs/op\n"
            "BenchmarkCgoHandleNewDelete-4    1000  50.0 ns/op  8 B/op  1 allocs/op\n"
        )
        with tempfile.TemporaryDirectory() as td:
            f = Path(td) / "bench.out"
            f.write_text(sample, encoding="utf-8")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = MOD.main(str(f))
            out = buf.getvalue()
        self.assertEqual(rc, 0)
        self.assertIn("n/a (baseline 0 ns/op)", out)
        self.assertNotIn("5000.0x", out)

    def test_fails_closed_on_empty_or_non_benchmark_file(self):
        with tempfile.TemporaryDirectory() as td:
            f = Path(td) / "empty.out"
            f.write_text("PASS\nok\tpkg\t0.002s\n", encoding="utf-8")
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                rc = MOD.main(str(f))
        self.assertEqual(rc, 1)
        self.assertIn("no benchmark rows matched", err.getvalue())

    def test_fails_cleanly_on_missing_file(self):
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            rc = MOD.main("/nonexistent/spike3-bench-missing.out")
        self.assertEqual(rc, 1)
        self.assertIn("cannot read", err.getvalue())

    def test_cli_without_args_exits_2_with_usage(self):
        res = subprocess.run(
            [sys.executable, str(SCRIPT)],
            capture_output=True, text=True, timeout=15,
        )
        self.assertEqual(res.returncode, 2)
        self.assertIn("usage:", res.stderr)

    def test_accepts_lines_without_benchmem_columns(self):
        sample = "BenchmarkRustSideObjGet-8  10  2097152.0 ns/op\n"
        with tempfile.TemporaryDirectory() as td:
            f = Path(td) / "bench.out"
            f.write_text(sample, encoding="utf-8")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = MOD.main(str(f))
            out = buf.getvalue()
        self.assertEqual(rc, 0)
        self.assertIn("P4 rust id resolve       = 2.00 ns/resolve", out)


if __name__ == "__main__":
    unittest.main()
