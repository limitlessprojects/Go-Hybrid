#!/usr/bin/env python3
"""Finite channel-rank model for proposal #4058; not a compiler proof."""

class Diagnostic:
    def __init__(self, code, message):
        self.code = code
        self.message = message

    def __repr__(self):
        return f"[{self.code}] {self.message}"


class ChannelPoset:
    def __init__(self):
        self.channels = {}
        self.edges = set()
        self.diagnostics = []

    def declare_channel(self, name: str, rank: int):
        if type(rank) is not int or rank < 0 or name in self.channels:
            raise ValueError("expected a unique channel with a nonnegative integer rank")
        self.channels[name] = rank

    def add_dependency(self, src: str, dst: str):
        if src not in self.channels or dst not in self.channels:
            raise ValueError("dependency endpoints must be declared")
        if self.channels[src] >= self.channels[dst]:
            self.diagnostics.append(Diagnostic("HYB-E4101", "dependency must increase rank"))
            return False
        self.edges.add((src, dst))
        return True

    def _reachable(self, src, dst):
        pending = [src]
        seen = {src}
        while pending:
            node = pending.pop()
            for a, b in self.edges:
                if a == node:
                    if b == dst:
                        return True
                    if b not in seen:
                        seen.add(b)
                        pending.append(b)
        return False

    def check_operation(self, held_dependencies: list, target_ch: str) -> bool:
        if any(c not in self.channels for c in [*held_dependencies, target_ch]):
            self.diagnostics.append(Diagnostic("HYB-E4101", "undeclared channel in wait operation"))
            return False
        for held in held_dependencies:
            if self.channels[held] >= self.channels[target_ch]:
                self.diagnostics.append(Diagnostic("HYB-E4101", "wait operation must increase rank"))
                return False
        return True

    def check_select_antichain(self, select_channels: list) -> bool:
        if any(c not in self.channels for c in select_channels):
            self.diagnostics.append(Diagnostic("HYB-E4102", "undeclared select channel"))
            return False
        for i, a in enumerate(select_channels):
            for b in select_channels[i + 1:]:
                if self._reachable(a, b) or self._reachable(b, a):
                    self.diagnostics.append(Diagnostic("HYB-E4102", f"select channels '{a}' and '{b}' are comparable"))
                    return False
        return True


def run_falsifier_suite():
    import unittest
    from itertools import combinations

    class PosetTests(unittest.TestCase):
        def setUp(self):
            self.p = ChannelPoset()
            for name, rank in [("a", 0), ("b", 1), ("c", 2), ("d", 1)]:
                self.p.declare_channel(name, rank)
            self.assertTrue(self.p.add_dependency("a", "b"))
            self.assertTrue(self.p.add_dependency("b", "c"))

        def test_ascending_waits(self):
            self.assertTrue(self.p.check_operation(["a"], "b"))
            self.assertTrue(self.p.check_operation(["b"], "c"))

        def test_equal_and_descending_waits(self):
            self.assertFalse(self.p.check_operation(["b"], "d"))
            self.assertFalse(self.p.check_operation(["c"], "a"))

        def test_direct_select(self):
            self.assertFalse(self.p.check_select_antichain(["a", "b"]))

        def test_transitive_select_both_orders(self):
            self.assertFalse(self.p.check_select_antichain(["a", "c"]))
            self.assertFalse(self.p.check_select_antichain(["c", "a"]))

        def test_incomparable_select(self):
            self.assertTrue(self.p.check_select_antichain(["b", "d"]))
            self.assertTrue(self.p.check_select_antichain(["a", "d"]))

        def test_unknown_channels(self):
            self.assertFalse(self.p.check_operation([], "unknown"))
            self.assertFalse(self.p.check_operation(["unknown"], "c"))
            self.assertFalse(self.p.check_select_antichain(["unknown"]))
            with self.assertRaises(ValueError):
                self.p.add_dependency("a", "unknown")

        def test_invalid_edges(self):
            self.assertFalse(self.p.add_dependency("c", "a"))
            self.assertFalse(self.p.add_dependency("a", "a"))
            self.assertFalse(self.p.add_dependency("b", "d"))
            self.assertEqual(self.p.edges, {("a", "b"), ("b", "c")})

        def test_invalid_declarations(self):
            for rank in (-1, True, 1.5):
                with self.assertRaises(ValueError):
                    self.p.declare_channel("x", rank)
            with self.assertRaises(ValueError):
                self.p.declare_channel("a", 2)

        def test_all_four_vertex_forward_graphs(self):
            names = list("abcd")
            possible = list(combinations(names, 2))
            for mask in range(1 << len(possible)):
                p = ChannelPoset()
                for i, name in enumerate(names):
                    p.declare_channel(name, i)
                edges = {e for i, e in enumerate(possible) if mask & (1 << i)}
                for a, b in edges:
                    self.assertTrue(p.add_dependency(a, b))
                closure = set(edges)
                for k in names:
                    for i in names:
                        for j in names:
                            if (i, k) in closure and (k, j) in closure:
                                closure.add((i, j))
                for bits in range(1 << len(names)):
                    subset = [n for i, n in enumerate(names) if bits & (1 << i)]
                    expected = not any((a, b) in closure or (b, a) in closure for a, b in combinations(subset, 2))
                    self.assertEqual(p.check_select_antichain(subset), expected, (mask, subset))

    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(PosetTests))
    if not result.wasSuccessful():
        raise SystemExit(1)


if __name__ == "__main__":
    run_falsifier_suite()
