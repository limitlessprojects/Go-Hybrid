#!/usr/bin/env python3
"""Tests for the W-4940 subtotal-regrouping spike.

Run from the spike folder:
    python3 -m unittest discover -s tests -v
"""

import os
import random
import re
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

from fixtures import calendar_fixture, fiscal_fixture  # noqa: E402
from plan import Plan, direct_totals  # noqa: E402
from checker import Checker  # noqa: E402
from fiscal import run_fiscal_experiment  # noqa: E402
from baseline import run_baseline  # noqa: E402
import emit_go  # noqa: E402

YEARS = (2024, 2025, 2026)
EXPECTED_EXTRAS = {2024: 9, 2025: 9, 2026: 10}
EXPECTED_FISCAL_EXTRAS = {2024: 9, 2025: 10, 2026: 11}


def make_plan(year):
    fx = calendar_fixture(year)
    return fx, Plan(fx.n, fx.producer_labels, fx.consumer_labels)


class TestGenerator(unittest.TestCase):
    def test_extra_counts_reproduce_proposer(self):
        for y in YEARS:
            _fx, plan = make_plan(y)
            self.assertEqual(len(plan.extras), EXPECTED_EXTRAS[y],
                             f"{y}: extra subtotal count")

    def test_basis_exhaustive_all_years(self):
        # The issue's verification: one unit on each possible day,
        # recovered months equal direct months. Linearity over the
        # integers makes the basis check sufficient.
        for y in YEARS:
            fx, plan = make_plan(y)
            for a in range(fx.n):
                amounts = [0] * fx.n
                amounts[a] = 1
                got = plan.recover(plan.measure(amounts))
                want = direct_totals(fx.n, fx.consumer_labels, amounts)
                self.assertEqual(got, want, f"{y} day {a}")

    def test_generator_is_grouping_driven_not_calendar_hardcoded(self):
        # A toy regrouping with no calendar anywhere: atoms 0..11,
        # producer blocks of 4, consumer blocks of 3.
        n = 12
        producer = [i // 4 for i in range(n)]
        consumer = [i // 3 for i in range(n)]
        plan = Plan(n, producer, consumer)
        self.assertEqual(len(plan.extras), 3)
        for a in range(n):
            amounts = [0] * n
            amounts[a] = 1
            self.assertEqual(plan.recover(plan.measure(amounts)),
                             direct_totals(n, consumer, amounts))
        ck = Checker(n, producer, consumer, plan.extra_atom_sets())
        self.assertTrue(ck.check(random_trials=20)["minimal"])


class TestChecker(unittest.TestCase):
    def test_checker_accepts_and_proves_minimal_all_years(self):
        for y in YEARS:
            fx, plan = make_plan(y)
            ck = Checker(fx.n, fx.producer_labels, fx.consumer_labels,
                         plan.extra_atom_sets())
            res = ck.check(random_trials=50)
            self.assertEqual(res["cross_cell_extras"], [])
            self.assertTrue(res["determinate"])
            self.assertEqual(res["basis_failures"], 0)
            self.assertEqual(res["random_failures"], 0)
            self.assertEqual(res["lower_bound"], EXPECTED_EXTRAS[y])
            self.assertTrue(res["minimal"])

    def test_ablation_every_extra_has_a_valid_witness(self):
        for y in YEARS:
            fx, plan = make_plan(y)
            ck = Checker(fx.n, fx.producer_labels, fx.consumer_labels,
                         plan.extra_atom_sets())
            for i in range(len(plan.extras)):
                w = ck.ablation_witness(i)
                self.assertIsNotNone(w, f"{y} extra {i} must be necessary")
                kept = [j for j in range(len(plan.extras)) if j != i]
                amt_pos = [0] * fx.n
                amt_neg = [0] * fx.n
                for a, v in w["positive"].items():
                    amt_pos[a] = v
                for a, v in w["negative"].items():
                    amt_neg[a] = v
                # identical stored summaries under the reduced plan...
                self.assertEqual(ck.measure(amt_pos, kept),
                                 ck.measure(amt_neg, kept))
                # ...but different true consumer totals
                self.assertNotEqual(ck.direct(amt_pos), ck.direct(amt_neg))

    def test_checker_rejects_incomplete_and_redundant_plans(self):
        fx, plan = make_plan(2026)
        extras = plan.extra_atom_sets()
        ck = Checker(fx.n, fx.producer_labels, fx.consumer_labels,
                     extras[:-1])
        det, _per = ck.determinacy()
        self.assertFalse(det, "dropping an extra must break determinacy")
        ck2 = Checker(fx.n, fx.producer_labels, fx.consumer_labels,
                      extras + [extras[0]])
        res2 = ck2.check(random_trials=10)
        self.assertTrue(res2["determinate"])
        self.assertFalse(res2["minimal"],
                         "a duplicated extra must fail minimality")

    def test_checker_flags_cross_cell_extra_as_out_of_contract(self):
        fx, plan = make_plan(2026)
        extras = plan.extra_atom_sets()
        cross = frozenset({0, fx.n - 1})  # spans two different weeks
        ck = Checker(fx.n, fx.producer_labels, fx.consumer_labels,
                     extras + [cross])
        self.assertEqual(ck.cross_cell_extras(), [len(extras)])

    def test_random_crosscheck_generator_vs_checker_vs_direct(self):
        fx, plan = make_plan(2026)
        ck = Checker(fx.n, fx.producer_labels, fx.consumer_labels,
                     plan.extra_atom_sets())
        rng = random.Random(20261129)
        for _ in range(100):
            amounts = [rng.randint(-99, 99) for _ in range(fx.n)]
            want = direct_totals(fx.n, fx.consumer_labels, amounts)
            self.assertEqual(plan.recover(plan.measure(amounts)), want)
            self.assertEqual(ck.recover(ck.measure(amounts)), want)


class TestDiagnosticPair(unittest.TestCase):
    def test_issue_pair_jan31_feb1_2026(self):
        # The issue's diagnostic: moving one unit from Saturday
        # 31 January to Sunday 1 February 2026 preserves the weekly
        # total and changes both monthly totals.
        fx, plan = make_plan(2026)
        jan31 = fx.days.index(__import__("datetime").date(2026, 1, 31))
        feb1 = fx.days.index(__import__("datetime").date(2026, 2, 1))
        a = [0] * fx.n
        b = [0] * fx.n
        a[jan31] = 1
        b[feb1] = 1
        stored_a = plan.measure(a)
        stored_b = plan.measure(b)
        self.assertEqual(stored_a[0], stored_b[0],
                         "weekly totals must be identical")
        self.assertNotEqual(stored_a[1], stored_b[1],
                            "the saved subtotal must separate the pair")
        rec_a = plan.recover(stored_a)
        rec_b = plan.recover(stored_b)
        # sparse canonical form: a missing label means a zero total
        self.assertEqual(rec_a.get(1, 0) - rec_b.get(1, 0), 1)  # January
        self.assertEqual(rec_b.get(2, 0) - rec_a.get(2, 0), 1)  # February


class TestFiscalExperiment(unittest.TestCase):
    def test_calendar_summary_cannot_answer_fiscal_2026(self):
        r = run_fiscal_experiment(2026)
        self.assertEqual(r["fiscal_periods"], 13)
        self.assertEqual(r["answered_by_calendar_summary"], 0)
        self.assertIsNotNone(r["witness"])
        # the machine-derived witness: one unit on 2026-01-15 vs one
        # unit on 2026-01-12 (same week, same calendar month)
        self.assertEqual(r["witness"]["positive"], {"2026-01-15": 1})
        self.assertEqual(r["witness"]["negative"], {"2026-01-12": 1})

    def test_fiscal_plan_from_scratch_is_exact_and_minimal(self):
        for y in YEARS:
            r = run_fiscal_experiment(y)
            self.assertEqual(r["fiscal_from_scratch"]["extras"],
                             EXPECTED_FISCAL_EXTRAS[y])
            self.assertEqual(r["fiscal_from_scratch"]["extras"],
                             r["fiscal_from_scratch"]["lower_bound"])
            self.assertTrue(r["fiscal_from_scratch"]["determinate"])

    def test_both_consumers_plan_recovers_both_groupings(self):
        y = 2026
        cal = calendar_fixture(y)
        fx = fiscal_fixture(y)
        pair = list(zip(cal.consumer_labels, fx.consumer_labels))
        plan = Plan(fx.n, fx.producer_labels, pair)
        self.assertEqual(len(plan.extras), 21)
        rng = random.Random(7)
        for _ in range(50):
            amounts = [rng.randint(-20, 20) for _ in range(fx.n)]
            got = plan.recover(plan.measure(amounts))
            self.assertEqual(got, direct_totals(fx.n, pair, amounts))


class TestBaseline(unittest.TestCase):
    def test_baseline_numbers_2026(self):
        b = run_baseline(2026)
        self.assertEqual(b["specialized"]["counters"], 63)
        self.assertEqual(b["both_totals"]["counters"], 65)
        self.assertAlmostEqual(
            b["specialized"]["increments_per_record"], 1 + 36 / 365)
        self.assertEqual(b["both_consumers_plan"]["counters"], 74)
        self.assertEqual(b["fiscal_answered"]["specialized"], 0)
        self.assertEqual(b["fiscal_answered"]["both_totals"], 0)
        self.assertEqual(b["fiscal_answered"]["both_consumers_plan"], 13)


def _parse_go_array(text, name):
    m = re.search(rf"var {name} = \[\d+\]int\{{([^}}]*)\}}", text)
    assert m, f"array {name} not found"
    return [int(x) for x in m.group(1).replace("\n", " ").split(",")
            if x.strip()]


class TestEmittedGo(unittest.TestCase):
    def test_emitted_tables_simulate_exactly(self):
        # No Go toolchain on this machine: parse the emitted tables
        # back and replay the Go code's exact operations in Python.
        here = os.path.join(os.path.dirname(__file__), "..", "emitted")
        with open(os.path.join(here, "reducer.go")) as f:
            reducer = f.read()
        with open(os.path.join(here, "recover.go")) as f:
            recover_src = f.read()
        week_of_day = _parse_go_array(reducer, "weekOfDay")
        split_of_day = _parse_go_array(reducer, "splitOfDay")
        final_month = _parse_go_array(recover_src, "finalMonthOfWeek")
        split_early = _parse_go_array(recover_src, "splitEarlyMonth")
        split_final = _parse_go_array(recover_src, "splitFinalMonth")
        self.assertEqual(len(week_of_day), 365)
        self.assertEqual(len(final_month), 53)
        self.assertEqual(len(split_early), 10)

        def go_add(weekly, extra, doy, amount):
            weekly[week_of_day[doy]] += amount
            k = split_of_day[doy]
            if k >= 0:
                extra[k] += amount

        def go_monthly(weekly, extra):
            m = [0] * 12
            for w, tot in enumerate(weekly):
                m[final_month[w]] += tot
            for k, sub in enumerate(extra):
                m[split_final[k]] -= sub
                m[split_early[k]] += sub
            return m

        fx = calendar_fixture(2026)

        def direct_monthly(amounts):
            out = direct_totals(fx.n, fx.consumer_labels, amounts)
            return [out.get(m, 0) for m in range(1, 13)]

        for a in range(fx.n):
            amounts = [0] * fx.n
            amounts[a] = 1
            weekly, extra = [0] * 53, [0] * 10
            go_add(weekly, extra, a, 1)
            self.assertEqual(go_monthly(weekly, extra),
                             direct_monthly(amounts), f"basis day {a}")
        rng = random.Random(4242)
        for _ in range(100):
            amounts = [rng.randint(-50, 50) for _ in range(fx.n)]
            weekly, extra = [0] * 53, [0] * 10
            for doy, amt in enumerate(amounts):
                if amt:
                    go_add(weekly, extra, doy, amt)
            self.assertEqual(go_monthly(weekly, extra),
                             direct_monthly(amounts))

    def test_emitted_tables_match_verified_plan(self):
        t = emit_go.build_tables(2026)
        fx, plan = make_plan(2026)
        self.assertEqual(t["week_of_day"], list(fx.producer_labels))
        self.assertEqual(t["splits"], len(plan.extras))
        # every day feeding a split sits in the earlier month of a
        # straddling week, per the plan's own extras
        planned = {}
        for idx, (_lab, atoms) in enumerate(plan.extras):
            for a in atoms:
                planned[a] = idx
        for doy in range(fx.n):
            self.assertEqual(t["split_of_day"][doy], planned.get(doy, -1))


if __name__ == "__main__":
    unittest.main()
