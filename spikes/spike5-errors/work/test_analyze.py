#!/usr/bin/env python3
"""Unit tests for spikes/spike5-errors/work/analyze.py."""
import contextlib
import importlib.util
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("analyze.py")
SPEC = importlib.util.spec_from_file_location("spike5_analyze", SCRIPT)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


class Spike5AnalyzeTests(unittest.TestCase):
    def test_computes_median_ns_and_median_allocs_not_last_write(self):
        sample = (
            "BenchmarkOkPath-4        1000  10.0 ns/op  16 B/op  2 allocs/op\n"
            "BenchmarkOkPath-4        1000  30.0 ns/op  16 B/op  2 allocs/op\n"
            "BenchmarkOkPath-4        1000  20.0 ns/op   0 B/op  0 allocs/op\n"
            "BenchmarkGoNativeOk-4    1000   5.0 ns/op   0 B/op  0 allocs/op\n"
        )
        with tempfile.TemporaryDirectory() as td:
            f = Path(td) / "bench.out"
            f.write_text(sample, encoding="utf-8")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = MOD.main(str(f))
            out = buf.getvalue()
        self.assertEqual(rc, 0)
        self.assertIn("E1 ok path            = 20.00 ns/op, 2 allocs (wrapped)", out)
        self.assertIn("crossing overhead vs native (T,error) = 15.00 ns (wrapped API)", out)

    def test_accepts_lines_without_benchmem_columns(self):
        sample = "BenchmarkWideDirect-8  500000  12.5 ns/op\n"
        with tempfile.TemporaryDirectory() as td:
            f = Path(td) / "bench.out"
            f.write_text(sample, encoding="utf-8")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = MOD.main(str(f))
            out = buf.getvalue()
        self.assertEqual(rc, 0)
        self.assertIn("E1 direct crossing    = 12.50 ns/op, 0 allocs", out)

    def test_fails_closed_on_empty_or_non_benchmark_file(self):
        with tempfile.TemporaryDirectory() as td:
            f = Path(td) / "empty.out"
            f.write_text("PASS\nok\tpkg\t0.001s\n", encoding="utf-8")
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                rc = MOD.main(str(f))
        self.assertEqual(rc, 1)
        self.assertIn("no benchmark rows matched", err.getvalue())

    def test_fails_cleanly_on_missing_file(self):
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            rc = MOD.main("/nonexistent/spike5-bench-missing.out")
        self.assertEqual(rc, 1)
        self.assertIn("cannot read", err.getvalue())

    def test_cli_without_args_exits_2_with_usage(self):
        res = subprocess.run(
            [sys.executable, str(SCRIPT)],
            capture_output=True, text=True, timeout=15,
        )
        self.assertEqual(res.returncode, 2)
        self.assertIn("usage:", res.stderr)

    def test_even_run_count_median_and_rust_loop_derived(self):
        sample = (
            "BenchmarkRustResultLoop-4  10  1048576.0 ns/op  0 B/op  0 allocs/op\n"
            "BenchmarkRustResultLoop-4  10  3145728.0 ns/op  0 B/op  0 allocs/op\n"
        )
        with tempfile.TemporaryDirectory() as td:
            f = Path(td) / "bench.out"
            f.write_text(sample, encoding="utf-8")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = MOD.main(str(f))
            out = buf.getvalue()
        self.assertEqual(rc, 0)
        self.assertIn("E6 rust Result (ok)   = 2.000 ns/iter", out)


if __name__ == "__main__":
    unittest.main()
