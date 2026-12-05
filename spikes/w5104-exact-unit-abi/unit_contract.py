#!/usr/bin/env python3
"""Spike verifier for #5104: integer foreign-call units as an exact, checked ABI contract.

This is the *checker stand-in*: given a bridge declaration the Hybrid checker
would see (endpoint admit predicate, affine conversion, destination range), it
either certifies the conversion as exact and in range for every admitted input
or refuses it with a concrete witness. The Go side (work/contract.go) is the
adapter the checker would synthesize; work/mock_bridge.go is the M2 mock bridge.

Usage:
  python3 unit_contract.py --check             # certificate vs rational oracle
  python3 unit_contract.py --check --live-go   # + the Go adapter/bridge suite
"""

import argparse
import itertools
import subprocess
import sys
from fractions import Fraction
from pathlib import Path

HERE = Path(__file__).resolve().parent


class Contract:
    """One integer scalar bridge: x in L..U with x = r (mod s), y = (a*x+b)/d.

    Dimensions are trusted input from the binding author (the proposal says so
    explicitly); this package only checks the arithmetic obligations.
    """

    def __init__(self, src_dim, dst_dim, lo, hi, r, s, a, b, dd, out_lo, out_hi):
        self.src_dim, self.dst_dim = src_dim, dst_dim
        self.lo, self.hi, self.r, self.s = lo, hi, r, s
        self.a, self.b, self.d = a, b, dd
        self.out_lo, self.out_hi = out_lo, out_hi

    def __iter__(self):
        return iter((self.src_dim, self.dst_dim, self.lo, self.hi, self.r,
                     self.s, self.a, self.b, self.d, self.out_lo, self.out_hi))

    @property
    def residue(self):
        """The declared class, normalized into [0, Step): r and r mod Step coincide."""
        return self.r % self.s


def first_admitted(c):
    return c.lo + (c.residue - c.lo) % c.s


def last_admitted(c):
    return c.hi - (c.hi - c.residue) % c.s


def certify(c):
    """(accepted, reason, witness). Mirrors the Go Certify in work/contract.go."""
    if not c.src_dim or c.src_dim != c.dst_dim:
        return False, "unknown or unequal dimensions", None
    if c.s <= 0 or c.d <= 0 or c.lo > c.hi or c.out_lo > c.out_hi:
        return False, "invalid contract", None
    f = first_admitted(c)
    l = last_admitted(c)
    if f > l:
        # The proposal's prototype accepts this vacuously. A real binding can
        # never reach it, so the contract is refused rather than certified.
        return False, "empty admitted domain", None
    if (c.a * f + c.b) % c.d:
        return False, "nonintegral conversion", f
    if f != l and (c.a * c.s) % c.d:
        return False, "nonintegral conversion", f + c.s
    y0 = (c.a * f + c.b) // c.d
    y1 = (c.a * l + c.b) // c.d
    if not (c.out_lo <= min(y0, y1) and max(y0, y1) <= c.out_hi):
        return False, "destination range exceeded", f if not c.out_lo <= y0 <= c.out_hi else l
    return True, "exact and in range for every admitted input", None


def oracle(c):
    """Exact rational enumeration. True = all admitted values exact and in range.

    None means the admitted domain is empty, which H1b tracks separately.
    """
    xs = [x for x in range(c.lo, c.hi + 1) if (x - c.residue) % c.s == 0]
    if not xs:
        return None
    return all(
        Fraction(c.a * x + c.b, c.d).denominator == 1
        and c.out_lo <= Fraction(c.a * x + c.b, c.d) <= c.out_hi
        for x in xs
    )


# --- M2 mock-bridge scenarios (the proposal's acceptance list) -------------

SCENARIOS = [
    # milliseconds known to be a multiple of 1000 -> seconds, exact
    ("accept ms(0..60000, step 1000) -> s", Contract("time", "time", 0, 60000, 0, 1000, 1, 0, 1000, 0, 60), True),
    # the same range with an unconstrained millisecond step -> rounding needed
    ("reject ms(0..60000, step 1) -> s", Contract("time", "time", 0, 60000, 0, 1, 1, 0, 1000, 0, 60), False),
    # seconds scaled to milliseconds overflow a u16 destination
    ("reject s(0..65535) -> ms into u16", Contract("time", "time", 0, 65535, 0, 1, 1000, 0, 1, 0, 65535), False),
    # Fahrenheit -> Celsius on the exact residue class: C = (5F - 160) / 9
    # r=32 is the proposal's own spelling of the class 32 mod 9 = 5; both work.
    ("accept F(-40..212, step 9, r=32) -> C", Contract("temperature", "temperature", -40, 212, 32, 9, 5, -160, 9, -128, 127), True),
    # the same affine conversion with an unrestricted input domain
    ("reject F(-40..212) -> C unrestricted", Contract("temperature", "temperature", -40, 212, 0, 1, 5, -160, 9, -128, 127), False),
]


def check_all(live_go=False):
    """H1/H1b exhaustive agreement + H3 scenarios (+ H2 when live_go)."""
    disagreements = []
    accepted = rejected_empty = witnesses = total = 0
    for lo, s, a, b, dd in itertools.product(range(-4, 5), range(1, 5), range(-3, 4),
                                             range(-2, 3), range(1, 5)):
        for hi in range(lo, 5):
            for r in range(s):
                total += 1
                c = Contract("time", "time", lo, hi, r, s, a, b, dd, -4, 3)
                ok, reason, w = certify(c)
                want = oracle(c)  # True / False / None (empty domain)
                if want is None:
                    good = ok is False and reason == "empty admitted domain"
                    rejected_empty += 1
                else:
                    good = ok == want
                if not good:
                    disagreements.append((tuple(c), ok, reason, want))
                if want is True:
                    accepted += 1
                if w is not None:
                    # A witness must be an admitted input whose conversion fails.
                    fixed = w - (w - c.residue) % c.s
                    witnesses += 1
                    y = Fraction(c.a * fixed + c.b, c.d)
                    if (not c.lo <= fixed <= c.hi
                            or (y.denominator == 1 and c.out_lo <= y <= c.out_hi)):
                        disagreements.append((tuple(c), "bad witness", w, want))
    scenarios = [(name, certify(c)[0] == want) for name, c, want in SCENARIOS]
    out = {
        "contracts": total,
        "accepted": accepted,
        "empty_domains_refused": rejected_empty,
        "witnesses": witnesses,
        "disagreements": disagreements,
        "scenarios_ok": all(ok for _, ok in scenarios),
        "scenarios": scenarios,
        "live_go": None,
    }
    if live_go:
        out["live_go"] = run_live_go()
    out["verified"] = (not disagreements and out["scenarios_ok"]
                       and (out["live_go"] is None or out["live_go"]["ok"]))
    return out


def run_live_go():
    """H2: the committed Go adapter must agree with this file's oracle."""
    proc = subprocess.run(["go", "test", "-run", "TestH2", "-v", "./..."],
                          cwd=HERE / "work", capture_output=True, text=True)
    return {"ok": proc.returncode == 0, "stdout": proc.stdout, "stderr": proc.stderr}


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--live-go", action="store_true")
    args = ap.parse_args(argv)
    if not args.check:
        ap.print_help()
        return 2
    res = check_all(live_go=args.live_go)
    if res["contracts"] != 63000:
        print("sweep size drifted from the pre-registered 63,000:", res["contracts"])
        res["verified"] = False
    for k in ("contracts", "accepted", "empty_domains_refused", "witnesses"):
        print(f"{k}: {res[k]}")
    for name, ok in res["scenarios"]:
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
    if res["live_go"] is not None:
        print("live Go:", "PASS" if res["live_go"]["ok"] else "FAIL")
        if not res["live_go"]["ok"]:
            print(res["live_go"]["stdout"][-3000:], res["live_go"]["stderr"][-3000:])
    if res["disagreements"]:
        print("DISAGREEMENTS:", len(res["disagreements"]))
        for d in res["disagreements"][:10]:
            print(" ", d)
    print("verified:", res["verified"])
    return 0 if res["verified"] else 1


if __name__ == "__main__":
    sys.exit(main())
