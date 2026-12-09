#!/usr/bin/env python3
"""Unit tests for W-2050 (#5312): panic_free interval-and-bounds certificates."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from panic_free_cert import (
    MAX_I5,
    MIN_I5,
    LEAF_PROGRAMS,
    CertReport,
    Interval,
    all_params,
    evaluate_concretely,
    mod_iv,
    trunc_div,
    verify_leaf,
)


def iv(name):
    return Interval(MIN_I5, MAX_I5)


class TestIntervalArithmetic(unittest.TestCase):
    def test_trunc_div_matches_go_semantics(self):
        self.assertEqual(trunc_div(7, 2), 3)
        self.assertEqual(trunc_div(-7, 2), -3)
        self.assertEqual(trunc_div(7, -2), -3)
        self.assertEqual(trunc_div(-7, -2), 3)

    def test_mod_iv_covers_negative_and_positive_ranges(self):
        self.assertEqual(mod_iv(Interval(-5, -1), Interval(-2, -1)), Interval(-1, 0))
        self.assertEqual(mod_iv(Interval(1, 5), Interval(2, 2)), Interval(0, 1))


class TestVerifierPrimitives(unittest.TestCase):
    def test_bounded_add_certifies(self):
        report = verify_leaf(
            {"a": Interval(-7, 7), "b": Interval(-7, 7)},
            [("guard_ge", "a", -7), ("guard_lt", "a", 8),
             ("guard_ge", "b", -7), ("guard_lt", "b", 8),
             ("add", "s", "a", "b")],
        )
        self.assertTrue(report.accepted)

    def test_unbounded_add_rejected_with_witness(self):
        report = verify_leaf({"a": iv("a"), "b": iv("b")}, [("add", "s", "a", "b")])
        self.assertFalse(report.accepted)
        self.assertIn("add overflow", report.reason)

    def test_div_by_zero_rejected(self):
        report = verify_leaf({"a": iv("a"), "b": iv("b")}, [("div", "q", "a", "b")])
        self.assertFalse(report.accepted)
        self.assertIn("possible zero", report.reason)

    def test_min_div_neg1_rejected(self):
        report = verify_leaf(
            {"a": Interval(-16, 15), "b": Interval(-4, -1)},
            [("div", "q", "a", "b")],
        )
        self.assertFalse(report.accepted)
        self.assertIn("MIN / -1", report.reason)

    def test_guard_ne_zero_excludes_zero(self):
        report = verify_leaf(
            {"a": Interval(0, 15), "b": Interval(0, 10)},
            [("guard_ne_zero", "b"), ("div", "q", "a", "b")],
        )
        self.assertTrue(report.accepted)

    def test_guard_ne_zero_narrows_to_positive(self):
        report = verify_leaf(
            {"a": Interval(1, 15), "b": Interval(-5, 0)},
            [("guard_ne_zero", "b"), ("div", "q", "a", "b")],
        )
        self.assertTrue(report.accepted)

    def test_straddling_guard_ne_zero_requires_split(self):
        report = verify_leaf({"a": Interval(-3, 3)}, [("guard_ne_zero", "a"), ("mul", "m", "a", "a")])
        self.assertFalse(report.accepted)
        self.assertIn("straddles zero", report.reason)

    def test_relational_bound_certifies_index(self):
        report = verify_leaf(
            {"i": iv("i"), "n": iv("n")},
            [("guard_ge", "n", 0), ("guard_ge", "i", 0),
             ("guard_lt_var", "i", "n"), ("index", "v", "n", "i")],
        )
        self.assertTrue(report.accepted)

    def test_index_without_upper_bound_rejected(self):
        report = verify_leaf(
            {"i": iv("i"), "n": iv("n")},
            [("guard_ge", "i", 0), ("guard_ge", "n", 0), ("index", "v", "n", "i")],
        )
        self.assertFalse(report.accepted)
        self.assertIn("not proven <", report.reason)

    def test_explicit_unwrap_rejected(self):
        report = verify_leaf({"a": iv("a")}, [("unwrap_none",)])
        self.assertFalse(report.accepted)
        self.assertIn("unwrap", report.reason)

    def test_dead_branch_short_circuits(self):
        report = verify_leaf({"a": Interval(3, 9)}, [("guard_lt", "a", 0), ("add", "s", "a", "a")])
        self.assertTrue(report.accepted)
        self.assertIn("dead branch", report.reason)

    def test_unknown_op_raises(self):
        with self.assertRaises(ValueError):
            verify_leaf({}, [("frobnicate", "x")])


class TestLeafProgramCorpus(unittest.TestCase):
    def test_eight_positives_certify(self):
        positives = {name: spec for name, spec in LEAF_PROGRAMS.items() if name.startswith("P")}
        self.assertEqual(len(positives), 8)
        for name, (params, stmts) in positives.items():
            with self.subTest(name=name):
                intervals = {pname: Interval(min(values), max(values)) for pname, values in params.items()}
                self.assertTrue(verify_leaf(intervals, stmts).accepted, name)

    def test_eight_negatives_reject(self):
        negatives = {name: spec for name, spec in LEAF_PROGRAMS.items() if name.startswith("N")}
        self.assertEqual(len(negatives), 8)
        for name, (params, stmts) in negatives.items():
            with self.subTest(name=name):
                intervals = {pname: Interval(min(values), max(values)) for pname, values in params.items()}
                self.assertFalse(verify_leaf(intervals, stmts).accepted, name)

    def test_no_false_accepts_against_exhaustive_oracle(self):
        for name, (params, stmts) in LEAF_PROGRAMS.items():
            with self.subTest(name=name):
                intervals = {pname: Interval(min(values), max(values)) for pname, values in params.items()}
                report = verify_leaf(intervals, stmts)
                oracle = evaluate_concretely(params, stmts)
                if report.accepted:
                    self.assertEqual(oracle.concrete_panics, 0, name)

    def test_oracle_state_counts_cover_the_domain(self):
        for name, (params, stmts) in LEAF_PROGRAMS.items():
            with self.subTest(name=name):
                oracle = evaluate_concretely(params, stmts)
                expected = (MAX_I5 - MIN_I5 + 1) ** len(params)
                self.assertEqual(oracle.states, expected)

    def test_cert_report_str(self):
        self.assertEqual(str(CertReport(True, "ok")), "ACCEPT — ok")
        self.assertEqual(str(CertReport(False, "bad")), "REJECT — bad")


if __name__ == "__main__":
    unittest.main()
