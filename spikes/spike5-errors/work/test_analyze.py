#!/usr/bin/env python3
"""Unit tests for spikes/spike5-errors/work/analyze.py."""
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import analyze  # noqa: E402


class Spike5AnalyzeTests(unittest.TestCase):
    def test_cli_rejects_missing_or_extra_args(self):
        err = io.StringIO()
        with redirect_stderr(err):
            self.assertEqual(analyze.cli([]), 2)
            self.assertEqual(analyze.cli(["a", "b"]), 2)
            self.assertEqual(analyze.cli(["--unknown"]), 2)
        self.assertIn("usage:", err.getvalue())

    def test_missing_and_non_utf8_files_return_exit_2(self):
        with tempfile.TemporaryDirectory() as td:
            missing = Path(td) / "nope.txt"
            bad = Path(td) / "bad.bin"
            bad.write_bytes(b"\xff\xfe\xfd")
            err = io.StringIO()
            with redirect_stderr(err):
                self.assertEqual(analyze.main(str(missing)), 2)
                self.assertEqual(analyze.main(str(bad)), 2)

    def test_empty_input_fails_closed(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "empty.txt"
            p.write_text("no benchmarks here\n", encoding="utf-8")
            err = io.StringIO()
            with redirect_stderr(err):
                self.assertEqual(analyze.main(str(p)), 1)
            self.assertIn("no benchmark lines found", err.getvalue())

    def test_median_allocs_used_across_runs(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "bench.txt"
            p.write_text(
                "BenchmarkOkPath-4\t1000\t12.0 ns/op\t16 B/op\t2 allocs/op\n"
                "BenchmarkOkPath-4\t1000\t14.0 ns/op\t16 B/op\t2 allocs/op\n"
                "BenchmarkOkPath-4\t1000\t16.0 ns/op\t0 B/op\t0 allocs/op\n",
                encoding="utf-8",
            )
            out = io.StringIO()
            with redirect_stdout(out):
                rc = analyze.main(str(p))
            self.assertEqual(rc, 0)
            self.assertIn("14.00", out.getvalue())
            self.assertIn("2 allocs (wrapped)", out.getvalue())


if __name__ == "__main__":
    unittest.main()
