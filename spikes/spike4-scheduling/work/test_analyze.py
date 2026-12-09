#!/usr/bin/env python3
"""Unit tests for spikes/spike4-scheduling/work/analyze.py."""
import contextlib
import importlib.util
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location(
    "spike4_analyze", Path(__file__).with_name("analyze.py")
)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


class Spike4AnalyzeTests(unittest.TestCase):
    def test_s4_p99_latency_overhead_subtracts_d_in_milliseconds(self):
        cells = [
            {"mech": "M3", "n": 1000, "frac_pct": 1, "d_ms": 100, "wall_s": 1.2,
             "done": 1000, "p99_us": 101500, "canary_p99_us": 50, "peak_threads": 20},
            {"mech": "M3", "n": 1000, "frac_pct": 1, "d_ms": 1, "wall_s": 0.2,
             "done": 1000, "p99_us": 2500, "canary_p99_us": 50, "peak_threads": 20},
        ]
        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            (work / "matrix.sandbox.jsonl").write_text(
                "\n".join(json.dumps(c) for c in cells) + "\n", encoding="utf-8"
            )
            buf = io.StringIO()
            with patch.object(MOD, "WORK", work), contextlib.redirect_stdout(buf):
                MOD.main()
            out = buf.getvalue()
        self.assertIn("(1k,1%,100ms) p99 latency overhead: 1.50 ms (<=5ms) -> PASS", out)
        self.assertIn("(1k,1%,1ms) p99 latency overhead: 1.50 ms (<=5ms) -> PASS", out)

    def test_s4_p99_latency_overhead_fails_above_5ms(self):
        cells = [
            {"mech": "M3", "n": 1000, "frac_pct": 1, "d_ms": 100, "wall_s": 1.2,
             "done": 1000, "p99_us": 106500},
        ]
        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            (work / "matrix.sandbox.jsonl").write_text(json.dumps(cells[0]) + "\n", encoding="utf-8")
            buf = io.StringIO()
            with patch.object(MOD, "WORK", work), contextlib.redirect_stdout(buf):
                MOD.main()
            out = buf.getvalue()
        self.assertIn("(1k,1%,100ms) p99 latency overhead: 6.50 ms (<=5ms) -> FAIL", out)

    def test_load_cells_ignores_non_dict_and_invalid_json(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "matrix.jsonl"
            p.write_text(
                '{"mech": "M0", "n": 10, "frac_pct": 1, "d_ms": 1}\n'
                '[]\n123\n"hello"\nnull\n{bad json\n',
                encoding="utf-8",
            )
            cells = MOD.load_cells(p)
        self.assertEqual(len(cells), 1)
        self.assertEqual(cells[0]["mech"], "M0")

    def test_find_handles_partial_dicts(self):
        cells = [{"mech": "M0"}, {"mech": "M0", "n": 100, "frac_pct": 10, "d_ms": 5}]
        self.assertIsNotNone(MOD.find(cells, "M0", 100, 10, 5))
        self.assertIsNone(MOD.find(cells, "M1", 100, 10, 5))

    def test_zero_wall_s_gomaxprocs_and_null_fields_do_not_crash(self):
        cells = [
            {"mech": "M0", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 0.0,
             "done": 10000, "canary_p99_us": None, "note": None},
            {"mech": "M1", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 10.0,
             "done": 10000, "gomaxprocs": 0, "note": None},
            {"mech": "M2b", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 1.0,
             "done": 10000, "canary_p99_us": None, "note": None},
            {"mech": "M2a", "n": 10000, "frac_pct": 50, "d_ms": 100, "wall_s": 1.0,
             "done": 10000, "note": None},
        ]
        with tempfile.TemporaryDirectory() as td:
            work = Path(td)
            (work / "matrix.sandbox.jsonl").write_text(
                "\n".join(json.dumps(c) for c in cells) + "\n", encoding="utf-8"
            )
            buf = io.StringIO()
            with patch.object(MOD, "WORK", work), contextlib.redirect_stdout(buf):
                MOD.main()
            self.assertIn("analysis complete", buf.getvalue())

    def test_bench_medians_computes_medians(self):
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "bench.sandbox.out"
            p.write_text(
                "BenchmarkM2bZero-4  1000000  30.0 ns/op  0 B/op  0 allocs/op\n"
                "BenchmarkM2bZero-4  1000000  10.0 ns/op  0 B/op  0 allocs/op\n"
                "BenchmarkM2bZero-4  1000000  20.0 ns/op  0 B/op  0 allocs/op\n",
                encoding="utf-8",
            )
            bm = MOD.bench_medians(p)
        self.assertEqual(bm["BenchmarkM2bZero"], (20.0, 0, 0))


if __name__ == "__main__":
    unittest.main()
