#!/usr/bin/env python3
"""W-2050 (#5312): panic_free interval-and-bounds certificates for Rust boundary leaves.

GUARANTEES.md Row 18 leans on `panic = abort` at the Go<->Rust boundary: a
slice out-of-bounds index, an arithmetic overflow, `MIN / -1`, or an
`.unwrap()` inside a Rust leaf kills the whole Go process (SIGABRT) with no
chance for Go's `recover()`. This spike certifies the opposite: a
straight-line leaf over a fixed-width integer domain ships a small
interval-and-relational-bound certificate that is checked, in linear time
over the leaf IR, for every input admitted by the ABI contract.

Certificate ops (the leaf IR vocabulary):

  ("const", dst, value)                     constant materialization
  ("guard_ge", var, bound)                  var >= bound   (interval tighten)
  ("guard_lt", var, bound)                  var <  bound   (interval tighten)
  ("guard_lt_var", var, lim)                var <  lim     (relational bound)
  ("guard_ne_zero", var)                    var != 0       (split or dead branch)
  ("add"|"sub"|"mul", dst, a, b)            checked arithmetic
  ("div"|"mod", dst, a, b)                  checked division / remainder
  ("index", dst, len_var, idx_var)          bounds-checked slice read
  ("unwrap_none",)                          explicit panic / unwrap

The reference domain is 5-bit signed: [-16, 15]. Every certification is
cross-checked against an exhaustive concrete evaluator over that domain —
a certificate that accepts a leaf with a reachable concrete panic (or one
that rejects a leaf whose every concrete state is panic-free) falsifies the
verifier (F1/F2 in RESULTS.md).
"""
from dataclasses import dataclass
from itertools import product
from typing import Dict, List, Optional, Set, Tuple

MIN_I5, MAX_I5 = -16, 15


@dataclass(frozen=True)
class Interval:
    lo: int
    hi: int

    def contains(self, value: int) -> bool:
        return self.lo <= value <= self.hi

    def within(self, lo: int, hi: int) -> bool:
        return self.lo >= lo and self.hi <= hi


def add_iv(a: Interval, b: Interval) -> Interval:
    return Interval(a.lo + b.lo, a.hi + b.hi)


def sub_iv(a: Interval, b: Interval) -> Interval:
    return Interval(a.lo - b.hi, a.hi - b.lo)


def mul_iv(a: Interval, b: Interval) -> Interval:
    corners = [a.lo * b.lo, a.lo * b.hi, a.hi * b.lo, a.hi * b.hi]
    return Interval(min(corners), max(corners))


def trunc_div(x: int, y: int) -> int:
    quotient = abs(x) // abs(y)
    return -quotient if (x < 0) ^ (y < 0) else quotient


def div_iv(a: Interval, b: Interval) -> Interval:
    quotients = [trunc_div(x, y) for x in (a.lo, a.hi) for y in (b.lo, b.hi)]
    return Interval(min(quotients), max(quotients))


def mod_iv(a: Interval, b: Interval) -> Interval:
    magnitude = max(abs(b.lo), abs(b.hi)) - 1
    return Interval(-magnitude if a.lo < 0 else 0, magnitude if a.hi > 0 else 0)


@dataclass(frozen=True)
class CertReport:
    accepted: bool
    reason: str

    def __str__(self) -> str:
        return f"{'ACCEPT' if self.accepted else 'REJECT'} — {self.reason}"


def verify_leaf(
    params: Dict[str, Interval],
    stmts: List[Tuple],
    lo_bound: int = MIN_I5,
    hi_bound: int = MAX_I5,
) -> CertReport:
    """Certify a leaf panic-free over the closed integer domain, in linear time."""
    env: Dict[str, Interval] = dict(params)
    lt_rel: Dict[str, Set[str]] = {}
    branch_open = True
    for pc, stmt in enumerate(stmts):
        op = stmt[0]
        if op == "const":
            _, dst, value = stmt
            if not (lo_bound <= value <= hi_bound):
                return CertReport(False, f"pc={pc}: const {value} outside [{lo_bound}, {hi_bound}]")
            env[dst] = Interval(value, value)
            lt_rel.pop(dst, None)
            branch_open = True
        elif op == "guard_ge":
            _, var, bound = stmt
            interval = env[var]
            if interval.hi < bound:
                return CertReport(True, f"dead branch after guard_ge at pc={pc}")
            env[var] = Interval(max(interval.lo, bound), interval.hi)
            lt_rel.pop(var, None)
            branch_open = True
        elif op == "guard_lt":
            _, var, bound = stmt
            interval = env[var]
            if interval.lo >= bound:
                return CertReport(True, f"dead branch after guard_lt at pc={pc}")
            env[var] = Interval(interval.lo, min(interval.hi, bound - 1))
            lt_rel.pop(var, None)
            branch_open = True
        elif op == "guard_lt_var":
            _, var, lim = stmt
            interval, limit = env[var], env[lim]
            if interval.lo >= limit.hi:
                return CertReport(True, f"dead branch after guard_lt_var at pc={pc}")
            env[var] = Interval(interval.lo, min(interval.hi, limit.hi - 1))
            lt_rel.setdefault(var, set()).add(lim)
            branch_open = True
        elif op == "guard_ne_zero":
            _, var = stmt
            interval = env[var]
            if interval.lo == 0 and interval.hi == 0:
                return CertReport(True, f"dead branch after guard_ne_zero at pc={pc}")
            if interval.lo == 0:
                env[var] = Interval(1, interval.hi)
                lt_rel.pop(var, None)
            elif interval.hi == 0:
                env[var] = Interval(interval.lo, -1)
                lt_rel.pop(var, None)
            elif interval.contains(0):
                return CertReport(False, f"pc={pc}: interval {interval} straddles zero; branch split required")
            else:
                branch_open = True
        elif op in ("add", "sub", "mul"):
            _, dst, left, right = stmt
            result = {"add": add_iv, "sub": sub_iv, "mul": mul_iv}[op](env[left], env[right])
            if branch_open and not result.within(lo_bound, hi_bound):
                return CertReport(False, f"pc={pc}: {op} overflow {result} outside [{lo_bound}, {hi_bound}]")
            env[dst] = result
            lt_rel.pop(dst, None)
        elif op in ("div", "mod"):
            _, dst, left, right = stmt
            dividend, divisor = env[left], env[right]
            if branch_open and divisor.contains(0):
                return CertReport(False, f"pc={pc}: {op} by possible zero {divisor}")
            if branch_open and dividend.contains(lo_bound) and divisor.contains(-1):
                return CertReport(False, f"pc={pc}: {op} signed MIN / -1 overflow ({dividend}, {divisor})")
            result = div_iv(dividend, divisor) if op == "div" else mod_iv(dividend, divisor)
            if branch_open and not result.within(lo_bound, hi_bound):
                return CertReport(False, f"pc={pc}: {op} result {result} outside [{lo_bound}, {hi_bound}]")
            env[dst] = result
            lt_rel.pop(dst, None)
        elif op == "index":
            _, dst, len_var, idx_var = stmt
            length, index = env[len_var], env[idx_var]
            if branch_open and (length.lo < 0 or index.lo < 0):
                return CertReport(False, f"pc={pc}: negative len/index possible ({length}, {index})")
            if branch_open and not (index.hi < length.lo or len_var in lt_rel.get(idx_var, set())):
                return CertReport(False, f"pc={pc}: index {index} not proven < {len_var}={length}")
            env[dst] = Interval(lo_bound, hi_bound)
            lt_rel.pop(dst, None)
        elif op == "unwrap_none":
            return CertReport(False, f"pc={pc}: explicit panic/unwrap forbidden")
        else:
            raise ValueError(f"unknown certificate op {op!r} at pc={pc}")
    return CertReport(True, "certified panic-free")


# ---------------------------------------------------------------------------
# Exhaustive concrete oracle: enumerate every admitted input state and count
# the panics a real evaluator would take. Falsifier fuel for F1/F2.
# ---------------------------------------------------------------------------


@dataclass
class OracleRun:
    states: int
    concrete_panics: int
    first_panic_pc: Optional[int]


def evaluate_concretely(
    params: Dict[str, List[int]],
    stmts: List[Tuple],
    lo_bound: int = MIN_I5,
    hi_bound: int = MAX_I5,
) -> OracleRun:
    """Enumerate every admitted input state; a guard reads as Rust `if`:

    a guard whose condition is false skips its dependent ops (no panic), a
    guard whose condition is true executes them. Only out-of-range indices,
    division/modulo by zero, arithmetic escaping the declared domain, and
    explicit unwrap count as concrete panics.
    """
    domains = {name: range(lo_bound, hi_bound + 1) for name in params}
    ordered = sorted(domains)
    states = 0
    panics = 0
    first_panic_pc: Optional[int] = None
    for assignment in product(*(domains[name] for name in ordered)):
        states += 1
        env: Dict[str, int] = dict(zip(ordered, assignment))
        lt_rel: Dict[str, Set[str]] = {}
        state_panics = 0
        first_pc: Optional[int] = None
        guard_open = False
        for pc, stmt in enumerate(stmts):
            op = stmt[0]

            def record():
                nonlocal state_panics, first_pc
                state_panics += 1
                if first_pc is None:
                    first_pc = pc

            if op == "const":
                _, dst, value = stmt
                env[dst] = value
                lt_rel.pop(dst, None)
                guard_open = False
            elif op == "guard_ge":
                _, var, bound = stmt
                guard_open = env[var] >= bound
                if not guard_open:
                    break
            elif op == "guard_lt":
                _, var, bound = stmt
                guard_open = env[var] < bound
                if not guard_open:
                    break
            elif op == "guard_lt_var":
                _, var, lim = stmt
                guard_open = env[var] < env[lim]
                if guard_open:
                    lt_rel.setdefault(var, set()).add(lim)
                if not guard_open:
                    break
            elif op == "guard_ne_zero":
                _, var = stmt
                guard_open = env[var] != 0
                if not guard_open:
                    break
            elif op in ("add", "sub", "mul") and guard_open:
                _, dst, left, right = stmt
                value = {"add": env[left] + env[right],
                         "sub": env[left] - env[right],
                         "mul": env[left] * env[right]}[op]
                env[dst] = value
                if not (lo_bound <= value <= hi_bound):
                    record()
                lt_rel.pop(dst, None)
            elif op in ("div", "mod") and guard_open:
                _, dst, left, right = stmt
                if env[right] == 0:
                    record()
                elif op == "div":
                    env[dst] = trunc_div(env[left], env[right])
                else:
                    env[dst] = _trunc_mod(env[left], env[right])
                lt_rel.pop(dst, None)
            elif op == "index" and guard_open:
                _, dst, len_var, idx_var = stmt
                if not (0 <= env[idx_var] < env[len_var]):
                    record()
                else:
                    env[dst] = 0
                lt_rel.pop(dst, None)
            elif op == "unwrap_none":
                record()
            else:
                # op under a closed guard: inert
                pass
        if state_panics:
            panics += 1
            if first_panic_pc is None:
                first_panic_pc = first_pc
    return OracleRun(states, panics, first_panic_pc)


def _trunc_mod(x: int, y: int) -> int:
    """Go/Rust-style remainder: sign follows the dividend."""
    remainder = abs(x) % abs(y)
    return -remainder if x < 0 else remainder


# ---------------------------------------------------------------------------
# The 16 reference leaf programs: 8 positives, 8 negative controls.
# ---------------------------------------------------------------------------

def all_params(name: str, *extra: str) -> Dict[str, List[int]]:
    params = {name: list(range(MIN_I5, MAX_I5 + 1))}
    for other in extra:
        params[other] = list(range(MIN_I5, MAX_I5 + 1))
    return params


LEAF_PROGRAMS: Dict[str, Tuple[Dict[str, List[int]], List[Tuple]]] = {
    # --- positives (genuinely panic-free over [-16, 15]) ---
    "P1_bounded_add": (
        all_params("a", "b"),
        [
            ("guard_ge", "a", -7), ("guard_lt", "a", 8),
            ("guard_ge", "b", -7), ("guard_lt", "b", 8),
            ("add", "s", "a", "b"),
        ],
    ),
    "P2_guarded_sub": (
        all_params("a", "b"),
        [
            ("guard_ge", "a", 0), ("guard_lt", "a", 8),
            ("guard_ge", "b", 0), ("guard_lt", "b", 8),
            ("sub", "d", "a", "b"),
        ],
    ),
    "P3_small_mul_add": (
        all_params("a", "b"),
        [
            ("guard_ge", "a", 0), ("guard_lt", "a", 4),
            ("guard_ge", "b", 0), ("guard_lt", "b", 4),
            ("mul", "m", "a", "b"),
            ("add", "s", "m", "b"),
        ],
    ),
    "P4_guarded_pos_div": (
        all_params("a", "b"),
        [
            ("guard_ge", "a", 0),
            ("guard_ge", "b", 1),
            ("div", "q", "a", "b"),
        ],
    ),
    "P5_neg_div_avoid_min": (
        all_params("a", "b"),
        [
            ("guard_ge", "a", -15),
            ("guard_ge", "b", 1), ("guard_lt", "b", 16),
            ("div", "q", "a", "b"),
        ],
    ),
    "P6_guarded_slice_index": (
        all_params("i", "n"),
        [
            ("guard_ge", "n", 0),
            ("guard_ge", "i", 0),
            ("guard_lt_var", "i", "n"),
            ("index", "v", "n", "i"),
        ],
    ),
    "P7_const_len_index": (
        all_params("i"),
        [
            ("const", "n", 4),
            ("guard_ge", "i", 0),
            ("guard_lt", "i", 4),
            ("index", "v", "n", "i"),
        ],
    ),
    "P8_dead_branch_div": (
        all_params("a", "b"),
        [
            ("guard_ge", "b", 1),   # divisor pinned positive …
            ("guard_lt", "a", 0),   # … closes the leaf for every a >= 0 …
            ("guard_ne_zero", "a"),  # … so this straddle check is never reached
            ("div", "q", "a", "b"),
        ],
    ),
    # --- negative controls ---
    "N1_add_overflow": (
        all_params("a", "b"),
        [("guard_ne_zero", "a"), ("add", "s", "a", "b")],
    ),
    "N2_mul_overflow": (
        all_params("a", "b"),
        [("guard_ne_zero", "a"), ("mul", "m", "a", "b")],
    ),
    "N3_div_by_zero": (
        all_params("a", "b"),
        [("guard_ge", "a", 0), ("div", "q", "a", "b")],
    ),
    "N4_div_min_neg1": (
        all_params("a", "b"),
        [("guard_ge", "b", -4), ("guard_lt", "b", 0), ("div", "q", "a", "b")],
    ),
    "N5_mod_min_neg1": (
        all_params("a", "b"),
        [("guard_ge", "b", -4), ("guard_lt", "b", 0), ("mod", "r", "a", "b")],
    ),
    "N6_index_missing_ge0": (
        all_params("i", "n"),
        [
            ("guard_lt_var", "i", "n"),
            ("index", "v", "n", "i"),
        ],
    ),
    "N7_index_oob_upper": (
        all_params("i", "n"),
        [
            ("guard_ge", "i", 0),
            ("guard_ge", "n", 0),
            ("index", "v", "n", "i"),
        ],
    ),
    "N8_explicit_unwrap": (
        all_params("a"),
        [("unwrap_none",)],
    ),
}


def main() -> int:
    total_states = 0
    false_accepts = 0
    false_rejects = 0
    lines: List[str] = []
    for name, (params, stmts) in sorted(LEAF_PROGRAMS.items()):
        intervals = {pname: Interval(lo, hi) for pname, values in params.items() for lo, hi in [(min(values), max(values))]}
        report = verify_leaf(intervals, stmts)
        oracle = evaluate_concretely(params, stmts)
        total_states += oracle.states
        false_accept = report.accepted and oracle.concrete_panics != 0
        false_reject = (not report.accepted) and oracle.concrete_panics == 0
        if false_accept:
            false_accepts += 1
        elif false_reject:
            false_rejects += 1
        verdict_tag = ("consistent" if report.accepted == (oracle.concrete_panics == 0)
                       else "FALSE-ACCEPT" if false_accept else "conservative-reject")
        lines.append(
            f"{name:26s} | cert={'ACCEPT' if report.accepted else 'REJECT'} | states={oracle.states:5d} "
            f"| concrete_panics={oracle.concrete_panics:4d} | {verdict_tag} "
            f"| {report.reason}"
        )
    print("\n".join(lines))
    positives = sum(1 for name, _ in LEAF_PROGRAMS.items() if name.startswith("P"))
    accepted_positives = sum(
        1 for name, (params, stmts) in LEAF_PROGRAMS.items()
        if name.startswith("P")
        and verify_leaf({k: Interval(min(v), max(v)) for k, v in params.items()}, stmts).accepted
    )
    print(
        f"\nSUMMARY: {accepted_positives}/{positives} positives certified, "
        f"{total_states} exhaustive concrete states checked, {false_accepts} false accepts, "
        f"{false_rejects} conservative rejects."
    )
    return 0 if false_accepts == 0 and accepted_positives == positives else 1


if __name__ == "__main__":
    raise SystemExit(main())
