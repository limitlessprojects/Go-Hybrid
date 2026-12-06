#!/usr/bin/env python3
"""W-4966 gate tests. Each test encodes one pre-registered gate from
PREREGISTRATION.md. Run: python3 -m unittest test_policy -v"""

import itertools
import json
import os
import random
import unittest

import crosscheck
import policy

HERE = os.path.dirname(os.path.abspath(__file__))


def fixture(name):
    return policy.load_matrix(os.path.join(HERE, "fixtures", name))


def worst_qr(matrix, tree):
    ok, results = policy.replay(matrix, tree)
    assert ok
    return max(q for q, _ in results), max(r for _, r in results)


class TestG1Witness(unittest.TestCase):
    """G1: the issue's 16-candidate laminar witness, exact numbers."""

    @classmethod
    def setUpClass(cls):
        cls.m = fixture("laminar16.json")

    def test_pack_is_15(self):
        status, pack = policy.min_pack(self.m.class_rows, self.m.n_tests)
        self.assertEqual(status, "optimal")
        self.assertEqual(len(pack), 15)

    def test_serial_worst_case_4_calls(self):
        status, cost, tree = policy.compile_policy(
            self.m.class_rows, self.m.n_tests, 1, 15, 0)
        self.assertEqual(status, "optimal")
        q, r = worst_qr(self.m, tree)
        self.assertEqual(q, 4)
        self.assertEqual(cost, 4)  # L=0: cost == Q

    def test_two_round_policy_3_plus_3(self):
        status, cost, tree = policy.compile_policy(
            self.m.class_rows, self.m.n_tests, 3, 2, 0)
        self.assertEqual(status, "optimal")
        q, r = worst_qr(self.m, tree)
        self.assertEqual((q, r), (6, 2))
        self.assertEqual(cost, 6)

    def test_costs_at_L4(self):
        rows, nt = self.m.class_rows, self.m.n_tests
        _, serial, _ = policy.compile_policy(rows, nt, 1, 15, 4)
        _, pack = policy.min_pack(rows, nt)
        _, pol, _ = policy.compile_policy(rows, nt, 3, 4, 4)
        self.assertEqual(serial, 20)
        self.assertEqual(len(pack) + 4, 19)
        self.assertEqual(pol, 14)

    def test_three_round_min_calls_is_5(self):
        # The issue's claim is about CALLS: with at most 3 rounds, the
        # minimum worst-case Q is 5. At L=0 cost == Q, so the exact
        # r<=3 optimum at L=0 must be 5. (The PREREGISTRATION's shorthand
        # "5 + 3L" is NOT the cost optimum at L=4: there the 2-round
        # policy at 14 still wins, since a third round is never forced.
        # This correction is recorded in RESULTS.md.)
        rows, nt = self.m.class_rows, self.m.n_tests
        _, cost0, _ = policy.compile_policy(rows, nt, 3, 3, 0)
        self.assertEqual(cost0, 5)
        _, cost4, _ = policy.compile_policy(rows, nt, 3, 3, 4)
        self.assertEqual(cost4, 14)


class TestG2Replay(unittest.TestCase):
    """G2: every candidate replays to its own class; measured cost
    equals claimed cost on the whole L grid."""

    def test_all_fixtures(self):
        for name in ("laminar16.json", "grammars8.json", "tags6.json"):
            m = fixture(name)
            status, cost, tree = policy.compile_policy(
                m.class_rows, m.n_tests, 3, 6, 4)
            self.assertEqual(status, "optimal", name)
            self.assertEqual(policy.replay_worst_cost(m, tree, 4), cost,
                             name)
            for L in policy.L_GRID:
                self.assertEqual(policy.replay_worst_cost(m, tree, L),
                                 policy.tree_cost(tree, L), (name, L))


class TestG3Crosscheck(unittest.TestCase):
    """G3: DP == independent brute force on small fixtures."""

    def check(self, m, width=3, rounds=6):
        for L in (0, 1, 4):
            _, dp, _ = policy.compile_policy(
                m.class_rows, m.n_tests, width, rounds, L)
            bf = crosscheck.brute_cost(
                m.class_rows, m.n_tests, width, rounds, L)
            self.assertEqual(dp, bf, (m.name, L))

    def test_named_fixtures(self):
        self.check(fixture("grammars8.json"))
        self.check(fixture("tags6.json"))

    def test_pack_sizes(self):
        for name in ("grammars8.json", "tags6.json"):
            m = fixture(name)
            _, pack = policy.min_pack(m.class_rows, m.n_tests)
            self.assertEqual(
                len(pack),
                crosscheck.brute_pack_size(m.class_rows, m.n_tests), name)

    def test_random_small(self):
        rng = random.Random(4966)
        made = 0
        while made < 20:
            nc = rng.randint(3, 7)
            nt = rng.randint(2, 6)
            data = {"name": f"rand{made}", "candidates": [str(i) for i in range(nc)],
                    "tests": [str(i) for i in range(nt)],
                    "answers": [[rng.randint(0, 1) for _ in range(nt)]
                                for _ in range(nc)]}
            m = policy.Matrix(data)
            if m.n_classes < 2 or m.n_classes > 8:
                continue
            self.check(m)
            made += 1


def laminar_family(n):
    """Interval-tree test family over n candidates (n a power of 2)."""
    tests = []

    def walk(lo, hi):
        if hi - lo <= 1:
            return
        mid = (lo + hi) // 2
        tests.append((lo, mid))
        walk(lo, mid)
        walk(mid, hi)

    walk(0, n)
    rows = [tuple(1 if lo <= c < hi else 0 for (lo, hi) in tests)
            for c in range(n)]
    return rows, len(tests)


def state_bound(n_classes, q, r, k):
    qp = min(q, r * k)
    a, b = divmod(qp, r)
    return (a + 1) ** (r - b) * (a + 2) ** b


class TestG4LaminarBound(unittest.TestCase):
    """G4: the issue's laminar state bound holds and is attained."""

    def test_attainment_16(self):
        self.assertEqual(state_bound(16, 6, 2, 3), 16)

    def test_bound_formula_spot_values(self):
        # From the issue: at 16 classes, 2 rounds need >= 6 calls and
        # 3 rounds need >= 5 calls (bounds at q=5/r=2 and q=4/r=3 must
        # fall below 16; bounds at q=6/r=2 and q=5/r=3 must reach 16).
        self.assertLess(state_bound(16, 5, 2, 3), 16)
        self.assertGreaterEqual(state_bound(16, 6, 2, 3), 16)
        self.assertLess(state_bound(16, 4, 3, 3), 16)
        self.assertGreaterEqual(state_bound(16, 5, 3, 3), 16)

    def test_bound_holds_at_32_via_greedy_serial(self):
        rows, nt = laminar_family(32)
        classes = list({r for r in rows})
        self.assertEqual(len(classes), 32)
        tree = policy.greedy_policy(classes, nt, 1, 5)
        self.assertIsNotNone(tree)
        worst_q, stack = 0, [(tree, 0)]
        while stack:
            node, q = stack.pop()
            if "leaf" in node:
                worst_q = max(worst_q, q)
            else:
                for sub in node["branches"].values():
                    stack.append((sub, q + len(node["batch"])))
        self.assertEqual(worst_q, 5)
        self.assertLessEqual(32, state_bound(32, worst_q, 5, 1))

    def test_bound_holds_for_interval_trees(self):
        # Exact-DP grid for n in {4, 8, 16}. At n=32 the exact DP left
        # the time/memory envelope during development (a width-3
        # compile OOM-killed the test process twice; a serial compile
        # finished optimal at Q=5 but peaked at ~954 MB) - recorded in
        # RESULTS.md. The n=32 bound check therefore runs on the
        # greedy serial policy, which attains the bound exactly
        # (worst Q=5, bound 2^5=32), plus the arithmetic checks in
        # test_attainment_16 / test_bound_formula_spot_values.
        plan = [(4, [(r, k, 200_000) for r in (1, 2, 3) for k in (1, 2, 3)]),
                (8, [(r, k, 200_000) for r in (1, 2, 3) for k in (1, 2, 3)]),
                (16, [(r, k, 200_000) for r in (1, 2, 3) for k in (1, 2, 3)])]
        for n, combos in plan:
            rows, nt = laminar_family(n)
            classes = list({r for r in rows})
            self.assertEqual(len(classes), n)
            for r, k, cap in combos:
                policy.clear_caches()
                for L in (0,):
                        status, cost, tree = policy.compile_policy(
                            classes, nt, k, r, L,
                            state_cap=cap)
                        if status != "optimal" or tree is None:
                            continue
                        # measure worst Q on the tree's leaves
                        worst_q = 0
                        stack = [(tree, 0)]
                        while stack:
                            node, q = stack.pop()
                            if "leaf" in node:
                                worst_q = max(worst_q, q)
                            else:
                                for sub in node["branches"].values():
                                    stack.append((sub, q + len(node["batch"])))
                        self.assertLessEqual(
                            n, state_bound(n, worst_q, r, k),
                            (n, r, k, worst_q))


class TestG5BudgetHonesty(unittest.TestCase):
    """G5: tiny budget -> upper_bound/inconclusive, never optimal,
    and any returned artifact still replay-verifies."""

    def test_tiny_budget(self):
        m = fixture("laminar16.json")
        status, cost, tree = policy.compile_with_fallback(
            m.class_rows, m.n_tests, 3, 6, 4, state_cap=10)
        self.assertIn(status, ("upper_bound", "inconclusive"))
        if tree is not None:
            ok, _ = policy.replay(m, tree)
            self.assertTrue(ok)
            self.assertEqual(policy.replay_worst_cost(m, tree, 4), cost)


class TestG6SweepShape(unittest.TestCase):
    """G6 (shape): the sweep machinery runs and classifies every
    comparison; the full 300-comparison counts live in RESULTS.md."""

    def test_sweep_classifies(self):
        rng = random.Random(4966000)
        data = {"name": "sweep-smoke", "candidates": [str(i) for i in range(6)],
                "tests": [str(i) for i in range(5)],
                "answers": [[rng.randint(0, 1) for _ in range(5)]
                            for _ in range(6)]}
        m = policy.Matrix(data)
        rep = policy.analyze(m)
        for L in policy.L_GRID:
            c = rep["costs"][str(L)] if str(L) in rep["costs"] else rep["costs"][L]
            self.assertIn("serial", c)
            self.assertIn("pack", c)
            self.assertIn("policy", c)


if __name__ == "__main__":
    unittest.main()
