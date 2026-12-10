#!/usr/bin/env python3
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..")))
import channel_liveness_verifier as clv
from channel_liveness_verifier import PATTERNS, run_tests


class TestW4200Spike(unittest.TestCase):
    def test_pattern_count(self):
        self.assertEqual(len(PATTERNS), 20)

    def test_runner(self):
        self.assertEqual(run_tests(), 0)

    def test_rejects_empty_patterns(self):
        self.assertNotEqual(clv.run_tests(patterns=[]), 0)

    def test_rejects_duplicate_pattern_ids(self):
        dup = [
            ("P01", "First", "accept"),
            ("P01", "Duplicate", "accept"),
        ]
        errors = clv.validate_patterns(dup)
        self.assertTrue(any("duplicate" in e.lower() for e in errors), errors)

    def test_rejects_invalid_verdict_and_missing_rule(self):
        bad = [
            ("P01", "Bad verdict", "maybe"),
            ("P02", "Reject missing rule", "reject"),
            ("P03", "Reject malformed rule", "reject", "NOT-A-CODE"),
            ("P04", "Accept with stray rule", "accept", "HYB-E4004"),
        ]
        errors = clv.validate_patterns(bad)
        self.assertGreaterEqual(len(errors), 4, errors)

    def test_rejects_results_md_drift(self):
        with tempfile.TemporaryDirectory() as td:
            res_md = Path(td) / "RESULTS.md"
            res_md.write_text(
                "| Pattern | Description | Expected | Result | Diagnostic |\n"
                "|---------|-------------|----------|--------|------------|\n"
                "| P01 | Happy | Reject | PASS | HYB-E4004 |\n",
                encoding="utf-8",
            )
            sample = [("P01", "Happy", "accept")]
            rc = clv.run_tests(patterns=sample, results_path=res_md)
            self.assertNotEqual(rc, 0)

    def test_rejects_missing_results_md(self):
        with tempfile.TemporaryDirectory() as td:
            missing = Path(td) / "NONEXISTENT.md"
            sample = [("P01", "Happy", "accept")]
            rc = clv.run_tests(patterns=sample, results_path=missing)
            self.assertNotEqual(rc, 0)


if __name__ == "__main__":
    unittest.main()
