#!/usr/bin/env python3
"""Unit tests for spikes/spike4-scheduling/work/analyze.py."""
import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import analyze  # noqa: E402


class Spike4AnalyzeTests(unittest.TestCase):
    def test_s4_latency_overhead_uses_milliseconds_not_seconds(self):
        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            rows = [
                {"mech": "M0", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 1.0, "done": 10000},
                {"mech": "M3", "n": 1000, "frac_pct": 1, "d_ms": 100, "wall_s": 0.2, "done": 1000, "p99_us": 102000},
            ]
            (work / "matrix.sandbox.jsonl").write_text(
                "\n".join(json.dumps(r) for r in rows) + "\n", encoding="utf-8"
            )
            out = io.StringIO()
            with patch.object(analyze, "WORK", work), redirect_stdout(out):
                rc = analyze.main()
            self.assertEqual(rc, 0)
            self.assertIn("(1k,1%,100ms) p99 latency overhead: 2.00 ms (<=5ms) -> PASS", out.getvalue())

    def test_zero_baseline_wall_and_gomaxprocs_do_not_divide_by_zero(self):
        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            rows = [
                {"mech": "M0", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 0.0, "done": 10000},
                {"mech": "M1", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 10.0, "done": 10000, "gomaxprocs": 0},
                {"mech": "M2a", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 1.2, "done": 10000},
                {"mech": "M2b", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 1.2, "done": 10000},
            ]
            (work / "matrix.sandbox.jsonl").write_text(
                "\n".join(json.dumps(r) for r in rows) + "\n", encoding="utf-8"
            )
            out = io.StringIO()
            with patch.object(analyze, "WORK", work), redirect_stdout(out):
                rc = analyze.main()
            self.assertEqual(rc, 0)

    def test_malformed_and_non_dict_jsonl_fail_closed(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "matrix.sandbox.jsonl"
            p.write_text('{"mech":"M0"}\nnot-json\n', encoding="utf-8")
            with self.assertRaises(RuntimeError):
                analyze.load_cells(p)
            p.write_text('[1, 2, 3]\n', encoding="utf-8")
            with self.assertRaises(RuntimeError):
                analyze.load_cells(p)

    def test_empty_work_dir_returns_nonzero(self):
        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            out, err = io.StringIO(), io.StringIO()
            with patch.object(analyze, "WORK", work), redirect_stdout(out), redirect_stderr(err):
                rc = analyze.main()
            self.assertEqual(rc, 1)
            self.assertIn("no benchmark or matrix data found", err.getvalue())


if __name__ == "__main__":
    unittest.main()
