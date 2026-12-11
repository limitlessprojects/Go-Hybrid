#!/usr/bin/env python3
"""Independent brute-force optimal policy cost for W-4966.

Written separately from policy.py: no memoization, no shared helpers,
plain recursion over every batch choice at every node. Only usable on
small fixtures; that is the point - it cross-checks the DP exactly
where exhaustive enumeration is feasible (the same methodology the
issue's own experiments used: exact costs vs exhaustive enumeration).
"""

import itertools
import json
import sys


def brute_cost(class_rows, n_tests, width, max_rounds, L):
    """Minimum worst-case Q + L*R over all width-bounded policies."""

    def rec(classes, rounds_left):
        if len(classes) <= 1:
            return 0
        if rounds_left == 0:
            return float("inf")
        best = float("inf")
        sizes = range(1, min(width, n_tests) + 1)
        for size in sizes:
            for batch in itertools.combinations(range(n_tests), size):
                cells = {}
                for c in classes:
                    vec = tuple(class_rows[c][t] for t in batch)
                    cells.setdefault(vec, []).append(c)
                if len(cells) < 2:
                    continue
                worst = 0
                feasible = True
                for members in cells.values():
                    sub = rec(frozenset(members), rounds_left - 1)
                    if sub == float("inf"):
                        feasible = False
                        break
                    worst = max(worst, sub)
                if feasible:
                    best = min(best, size + L + worst)
        return best

    return rec(frozenset(range(len(class_rows))), max_rounds)


def brute_pack_size(class_rows, n_tests):
    """Minimum separating test set by raw subset enumeration."""
    target = len(class_rows)
    for size in range(0, n_tests + 1):
        for subset in itertools.combinations(range(n_tests), size):
            seen = {tuple(row[t] for t in subset) for row in class_rows}
            if len(seen) == target:
                return size
    return None


def main(argv):
    if len(argv) < 2:
        print("usage: crosscheck.py <fixture.json>")
        return 2
    with open(argv[1]) as f:
        data = json.load(f)
    rows = []
    seen = {}
    for row in data["answers"]:
        t = tuple(row)
        if t not in seen:
            seen[t] = len(rows)
            rows.append(t)
    print("classes:", len(rows), "tests:", len(data["tests"]))
    print("pack size (brute):", brute_pack_size(rows, len(data["tests"])))
    for L in (0, 1, 2, 4, 8, 16):
        c = brute_cost(rows, len(data["tests"]), 3, 6, L)
        print(f"policy width3 L={L}: {c}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
