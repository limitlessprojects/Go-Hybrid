#!/usr/bin/env python3
"""W-4966: bounded-round recognizer interrogation policies.

Standalone spike for issue #4966. Consumes a finite answer-vector matrix
(the output shape of #4807 / PR #4877: candidates x tests -> Boolean),
and compiles a bounded-round interrogation policy: each round asks a
batch of tests, the next batch depends on the Boolean answers so far.

Cost model (the issue's): a path costs Q + L*R, Q = total calls on the
path, R = sequential rounds on the path, L = round-launch cost in call
units. Objective: worst case over candidates.

Baselines: exact fixed pack (one round, minimum separating test set) and
exact serial policy (batch width 1). Exact search is budget-capped; on
exhaustion the result degrades to a replay-verified greedy upper bound
and is NEVER labeled optimal.

Python 3 stdlib only.
"""

import itertools
import json
import sys

INF = float("inf")
DEFAULT_STATE_CAP = 200_000
DEFAULT_NODE_CAP = 200_000
L_GRID = (0, 1, 2, 4, 8, 16)


# ---------------------------------------------------------------- matrix

class Matrix:
    def __init__(self, data):
        self.name = data["name"]
        self.candidates = list(data["candidates"])
        self.tests = list(data["tests"])
        self.rows = [tuple(int(b) for b in row) for row in data["answers"]]
        if len(self.rows) != len(self.candidates):
            raise ValueError("answers/candidates length mismatch")
        for row in self.rows:
            if len(row) != len(self.tests):
                raise ValueError("row width mismatch")
            if any(b not in (0, 1) for b in row):
                raise ValueError("answers must be Boolean")
        # equivalence classes: identical rows are one class
        self.class_of_row = {}
        self.class_rows = []
        self.candidate_class = []
        for row in self.rows:
            if row not in self.class_of_row:
                self.class_of_row[row] = len(self.class_rows)
                self.class_rows.append(row)
            self.candidate_class.append(self.class_of_row[row])

    @property
    def n_classes(self):
        return len(self.class_rows)

    @property
    def n_tests(self):
        return len(self.tests)


def load_matrix(path):
    with open(path) as f:
        return Matrix(json.load(f))


_PARTITION_CACHE = {}
_ROWS_KEYS = {}


def clear_caches():
    _PARTITION_CACHE.clear()
    _ROWS_KEYS.clear()


def _rows_key(class_rows):
    """Stable cache key for a class_rows list. Keeps a strong reference
    to the list so its id cannot be recycled while cached."""
    k = _ROWS_KEYS.get(id(class_rows))
    if k is None:
        k = (len(class_rows), tuple(class_rows))
        _ROWS_KEYS[id(class_rows)] = (k, class_rows)
        return k
    return k[0]


_PARTITION_CACHE_CAP = 400_000


def _cache_put(key, value):
    # The cache is a pure optimization; past the cap, compute without
    # storing (unbounded growth OOM-killed a 32-class compile during
    # development - recorded in RESULTS.md).
    if len(_PARTITION_CACHE) < _PARTITION_CACHE_CAP:
        _PARTITION_CACHE[key] = value


def partition(class_rows, classes, batch):
    """Split a set of class ids by their answer vector on `batch`.
    Computed by successive single-test refinement so that batches
    sharing a prefix share cached sub-partitions."""
    key = (_rows_key(class_rows), classes, batch)
    hit = _PARTITION_CACHE.get(key)
    if hit is not None:
        return hit
    if len(batch) == 1:
        t = batch[0]
        zero = frozenset(c for c in classes if class_rows[c][t] == 0)
        one = classes - zero
        out = {}
        if zero:
            out[(0,)] = zero
        if one:
            out[(1,)] = one
        _cache_put(key, out)
        return out
    t, rest = batch[0], batch[1:]
    zero = frozenset(c for c in classes if class_rows[c][t] == 0)
    one = classes - zero
    out = {}
    for part, bit in ((zero, 0), (one, 1)):
        if not part:
            continue
        for vec, cell in partition(class_rows, part, rest).items():
            out[(bit,) + vec] = cell
    _cache_put(key, out)
    return out


def distinct_batches(class_rows, classes, batches):
    """Dedupe batches by the partition they induce on `classes`:
    for a fixed partition, the smallest batch dominates (same cells,
    lower cost), so keep only the smallest batch per partition."""
    by_partition = {}
    for batch in batches:
        cells = partition(class_rows, classes, batch)
        if len(cells) < 2:
            continue
        sig = frozenset(cells.values())
        if sig not in by_partition or len(batch) < len(by_partition[sig][0]):
            by_partition[sig] = (batch, cells)
    return list(by_partition.values())


def all_batches(n_tests, width):
    out = []
    for size in range(1, min(width, n_tests) + 1):
        out.extend(itertools.combinations(range(n_tests), size))
    return out


# ------------------------------------------------------- exact DP policy

class BudgetExceeded(Exception):
    pass


def compile_policy(class_rows, n_tests, width, max_rounds, L,
                   state_cap=DEFAULT_STATE_CAP):
    """Exact minimax DP. Returns (status, worst_cost, tree).

    status is "optimal" when the search exhausted within budget,
    "inconclusive" when no policy exists within max_rounds.
    Raises BudgetExceeded when the state cap fires (caller degrades).
    """
    batches = all_batches(n_tests, width)
    memo = {}
    states = [0]

    def solve(classes, rounds_left):
        if len(classes) <= 1:
            only = next(iter(classes)) if classes else None
            return 0, {"leaf": only}
        if rounds_left == 0:
            return INF, None
        key = (classes, rounds_left)
        if key in memo:
            return memo[key]
        states[0] += 1
        if states[0] > state_cap:
            raise BudgetExceeded()
        best_cost, best_tree = INF, None
        for batch, cells in distinct_batches(class_rows, classes, batches):
            worst, branches, ok = 0, {}, True
            for vec, cell in cells.items():
                c, t = solve(cell, rounds_left - 1)
                if c == INF:
                    ok = False
                    break
                worst = max(worst, c)
                branches["".join(str(b) for b in vec)] = t
            if not ok:
                continue
            total = len(batch) + L + worst
            if total < best_cost:
                best_cost = total
                best_tree = {"batch": list(batch), "branches": branches}
        memo[key] = (best_cost, best_tree)
        return memo[key]

    full = frozenset(range(len(class_rows)))
    cost, tree = solve(full, max_rounds)
    if cost == INF:
        return "inconclusive", INF, None
    return "optimal", cost, tree


def greedy_policy(class_rows, n_tests, width, max_rounds):
    """Greedy verified upper bound: batch maximizing the number of
    realized cells (ties: smaller batch, then lexicographic)."""
    batches = all_batches(n_tests, width)

    def build(classes, rounds_left):
        if len(classes) <= 1:
            return {"leaf": next(iter(classes)) if classes else None}
        if rounds_left == 0:
            return None
        best = None
        for batch in batches:
            cells = partition(class_rows, classes, batch)
            if len(cells) < 2:
                continue
            key = (len(cells), -len(batch),
                   tuple(-t for t in batch))
            if best is None or key > best[0]:
                best = (key, batch, cells)
        if best is None:
            return None
        _, batch, cells = best
        branches = {}
        for vec, cell in cells.items():
            sub = build(cell, rounds_left - 1)
            if sub is None:
                return None
            branches["".join(str(b) for b in vec)] = sub
        return {"batch": list(batch), "branches": branches}

    return build(frozenset(range(len(class_rows))), max_rounds)


def compile_with_fallback(class_rows, n_tests, width, max_rounds, L,
                          state_cap=DEFAULT_STATE_CAP):
    """Returns (status, cost_at_L, tree). Degrades honestly on budget."""
    try:
        status, cost, tree = compile_policy(
            class_rows, n_tests, width, max_rounds, L, state_cap)
        if status == "optimal":
            return status, cost, tree
        return status, cost, tree
    except BudgetExceeded:
        tree = greedy_policy(class_rows, n_tests, width, max_rounds)
        if tree is None:
            return "inconclusive", INF, None
        return "upper_bound", tree_cost(tree, L), tree


# ------------------------------------------------------------- evaluation

def tree_cost(tree, L):
    """Worst-case Q + L*R over all leaves of a policy tree."""
    worst = 0
    stack = [(tree, 0, 0)]
    while stack:
        node, q, r = stack.pop()
        if "leaf" in node:
            worst = max(worst, q + L * r)
        else:
            for sub in node["branches"].values():
                stack.append((sub, q + len(node["batch"]), r + 1))
    return worst


def replay(matrix, tree):
    """Walk every candidate through the tree using its own row.
    Returns (ok, per-candidate (Q, R) list). Independent of the DP."""
    results = []
    ok = True
    for idx, row in enumerate(matrix.rows):
        node, q, r = tree, 0, 0
        while "leaf" not in node:
            vec = "".join(str(row[t]) for t in node["batch"])
            if vec not in node["branches"]:
                ok = False
                node = {"leaf": None}
                break
            q += len(node["batch"])
            r += 1
            node = node["branches"][vec]
        if node.get("leaf") != matrix.candidate_class[idx]:
            ok = False
        results.append((q, r))
    return ok, results


def replay_worst_cost(matrix, tree, L):
    ok, results = replay(matrix, tree)
    if not ok:
        return None
    return max(q + L * r for q, r in results)


# ------------------------------------------------------------ fixed pack

def separating_pairs(class_rows):
    pairs = []
    for i in range(len(class_rows)):
        for j in range(i + 1, len(class_rows)):
            pairs.append((i, j))
    return pairs


def min_pack(class_rows, n_tests, node_cap=DEFAULT_NODE_CAP):
    """Exact minimum separating test set, by BFS over the partition
    lattice: a state is the partition of classes induced by the tests
    chosen so far; a test refines it. BFS depth = pack size, so the
    first discrete partition reached is a minimum pack.
    Returns (status, frozenset of test indices)."""
    n = len(class_rows)
    start = frozenset([frozenset(range(n))])
    target_size = n

    def refine(part, t):
        out = []
        for cell in part:
            zero = frozenset(c for c in cell if class_rows[c][t] == 0)
            one = cell - zero
            if zero:
                out.append(zero)
            if one:
                out.append(one)
        return frozenset(out)

    from collections import deque
    seen = {start: None}  # partition -> (parent partition, test used)
    queue = deque([start])
    nodes = 0
    while queue:
        part = queue.popleft()
        if len(part) == target_size:
            chosen = []
            cur = part
            while seen[cur] is not None:
                prev, t = seen[cur]
                chosen.append(t)
                cur = prev
            return "optimal", frozenset(chosen)
        for t in range(n_tests):
            nxt = refine(part, t)
            if nxt == part or nxt in seen:
                continue
            nodes += 1
            if nodes > node_cap:
                # degrade: greedy separating set (verified cover)
                return "upper_bound", _greedy_pack(class_rows, n_tests)
            seen[nxt] = (part, t)
            queue.append(nxt)
    return "inconclusive", frozenset()


def _greedy_pack(class_rows, n_tests):
    pairs = separating_pairs(class_rows)
    uncovered = set(range(len(pairs)))
    chosen = []
    while uncovered:
        def gain(t):
            return sum(1 for p in uncovered
                       if class_rows[pairs[p][0]][t]
                       != class_rows[pairs[p][1]][t])
        t = max(range(n_tests), key=gain)
        chosen.append(t)
        uncovered = {p for p in uncovered
                     if class_rows[pairs[p][0]][t]
                     == class_rows[pairs[p][1]][t]}
    return frozenset(chosen)


# ------------------------------------------------------------------ CLI

def analyze(matrix, width=3, max_rounds=6, state_cap=DEFAULT_STATE_CAP):
    """Full comparison for one matrix. Returns a report dict."""
    rows, nt = matrix.class_rows, matrix.n_tests
    report = {"fixture": matrix.name, "candidates": len(matrix.candidates),
              "classes": matrix.n_classes, "tests": nt}
    pack_status, pack = min_pack(rows, nt)
    report["pack"] = {"status": pack_status, "size": len(pack),
                      "tests": sorted(pack)}
    report["costs"] = {}
    for L in L_GRID:
        _, serial_cost, _ = compile_with_fallback(
            rows, nt, 1, nt, L, state_cap)
        p_status, p_cost, p_tree = compile_with_fallback(
            rows, nt, width, max_rounds, L, state_cap)
        report["costs"][L] = {
            "serial": serial_cost,
            "pack": len(pack) + L,
            "policy": p_cost,
            "policy_status": p_status,
        }
        if L == 4:
            report["artifact_tree"] = p_tree
            report["artifact_status"] = p_status
    return report


def main(argv):
    if len(argv) < 2:
        print("usage: policy.py <fixture.json> [out.json]")
        return 2
    matrix = load_matrix(argv[1])
    report = analyze(matrix)
    ok, _ = replay(matrix, report["artifact_tree"])
    report["replay_ok"] = ok
    text = json.dumps(report, indent=1, default=str)
    if len(argv) > 2:
        with open(argv[2], "w") as f:
            f.write(text + "\n")
    print(text)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
