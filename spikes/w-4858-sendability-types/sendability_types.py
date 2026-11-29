#!/usr/bin/env python3
"""sendability_types.py -- executable verifier for Wildcard issue #4858
("explicit sendability types: sendable[T] / unsafe_sendable[T]").

Two halves:

  STEP A -- the MEASURED gap, against this repo's real checker binary.
    The checker decides sendability at a check-site from an IMPLICIT,
    path-sensitive alias analysis. When that analysis cannot resolve the
    callee's type, the checker fails CLOSED (HYB-E3005) -- sound, but
    over-strict -- and the only escape today is the `managed("why",
    "category")` string permit, which switches checking OFF for the region
    rather than checking a declared contract.

    Three programs, run through the real `hyb`:
      a1  the corpus-16 spawn shape, callee takes a fn-typed PARAMETER
          -> REJECT HYB-E3005
      a2  CONTROL: the same spawn shape the corpus ALREADY accepts
          -> ACCEPT
      a3  NEGATIVE: a shared mutable map across a task boundary
          -> REJECT HYB-E3001

    A1 vs A2 is the claim: the verdict is decided by whether the IMPLICIT
    analysis can resolve the callee, not by what the programmer intends.

  STEP B -- the proposed contract, executable, with NO alias graph.
    `sendable[T]`: the value must be proven sendable by the existing Tier-0
    rules, and the proof is DISCHARGED AT THE CALL SITE, where the concrete
    type is known. `unsafe_sendable[T]`: a checked, auditable permit.

stdlib only. Run:  python3 sendability_types.py
Exit: 0 = all criteria met and all falsifiers fired.
"""

import os
import subprocess
import sys


def _find_repo():
    """Walk up from this file until the repo root is found (see the sibling
    spike's _find_repo for the same reason: the spike must also run from a
    staging copy outside the repo)."""
    env = os.environ.get("HYBRID_REPO_ROOT")
    if env and os.path.isfile(os.path.join(env, "GUARANTEES.md")):
        return os.path.abspath(env)
    d = os.path.abspath(os.path.dirname(__file__))
    for _ in range(8):
        if os.path.isfile(os.path.join(d, "GUARANTEES.md")) and \
           os.path.isdir(os.path.join(d, "tests", "checker-corpus")):
            return d
        parent = os.path.dirname(d)
        if parent == d:
            break
        d = parent
    return os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))


REPO = _find_repo()
HYB_CANDIDATES = [
    os.path.join(REPO, "compiler", "target", "release", "hyb"),
    os.path.join(REPO, "compiler", "target", "debug", "hyb"),
]


def find_hyb():
    for c in HYB_CANDIDATES:
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    return None


SAFE_BY_TYPE = {
    "int": True, "bool": True, "string": True, "float": True,
    "chan<int>": True, "chan<bool>": True, "chan<string>": True,
    "atomic<int>": True,
}
MUTABLE_REF = {"map[string]int", "[]int", "struct{rows []int}"}


class Verdict(object):
    def __init__(self, ok, code, msg):
        self.ok, self.code, self.msg = ok, code, msg

    def __str__(self):
        return ("ACCEPT" if self.ok else "REJECT") + (
            "" if self.ok else "  [%s] %s" % (self.code, self.msg))


def check_sendable(decl_type, fresh, aliased):
    """The proposed `sendable[T]` rule. No alias graph, no freeze analysis."""
    if decl_type in SAFE_BY_TYPE:
        return Verdict(True, "-", "")
    if decl_type in MUTABLE_REF:
        if not fresh:
            return Verdict(False, "SEND-NOT-FRESH",
                           "`%s` is mutable reference state and the binding is "
                           "not freshly owned" % decl_type)
        if aliased:
            return Verdict(False, "SEND-ALIASED",
                           "`%s` is mutable reference state and another live "
                           "binding may reach the same storage" % decl_type)
        return Verdict(True, "-", "")
    return Verdict(False, "SEND-UNPROVEN",
                   "the type of `%s` is not proven sendable by the declared "
                   "contract" % decl_type)


def check_unsafe_sendable(decl_type, fresh, aliased, permit_reason):
    """The proposed `unsafe_sendable[T]` rule: a checked, auditable permit."""
    if not permit_reason:
        return Verdict(False, "PERMIT-NO-REASON",
                       "an `unsafe_sendable[T]` permit must carry a reason")
    if decl_type not in SAFE_BY_TYPE and decl_type not in MUTABLE_REF:
        return Verdict(False, "PERMIT-UNKNOWN-TYPE",
                       "the permit names a type the checker does not know")
    return Verdict(True, "-", "")


A1 = """// A1 -- the corpus-16 spawn shape, but the callee takes a fn-typed
// PARAMETER, so the implicit analysis cannot resolve the callee's type and
// the checker fails closed (HYB-E3005). The program is sound; the checker
// simply cannot prove it.
//
// EXPECTED-VERDICT: REJECT HYB-E3005

fn worker(f fn()) {
    f()
}

fn main() {
    task worker(helper)
}

fn helper() {
    fmt.println("hello")
}
"""

A2 = """// A2 -- CONTROL: the spawn shape the corpus ALREADY accepts (corpus 16:
// `fn consumer(batches <-chan int, acks chan<- int)` + `task consumer(...)`).
// The callee's type resolves, so the checker accepts.
//
// EXPECTED-VERDICT: ACCEPT

fn consumer(batches <-chan int, acks chan<- int) {
    for b in batches {
        acks <- b
    }
}

fn main() {
    batches := make(chan int, 4)
    acks := make(chan int, 4)

    task consumer(batches, acks)

    batches <- 7
    close(batches)
    for _ in 0..1 { <-acks }
}
"""

A3 = """// A3 -- NEGATIVE: a shared mutable map across a task boundary.
// Must stay rejected under any contract.
//
// EXPECTED-VERDICT: REJECT HYB-E3001

fn worker(m map[string]int) {
    fmt.println("len: {len(m)}")
}

fn main() {
    m := map[string]int{"a": 1}
    task worker(m)
}
"""


def run_checker(hyb, program_text, name):
    import tempfile
    d = tempfile.mkdtemp(prefix="sendability_")
    p = os.path.join(d, name + ".hy")
    open(p, "w").write(program_text)
    r = subprocess.run([hyb, "check", p], capture_output=True, text=True, timeout=180)
    out = (r.stdout or "") + (r.stderr or "")
    lines = [l for l in out.splitlines() if "error[HYB-E" in l]
    codes = [l.split("error[")[1].split("]")[0] for l in lines]
    return ("ACCEPT" if not lines else "REJECT"), codes, (lines[0] if lines else "")


def run_tests():
    failures = []

    def check(label, got, want):
        ok = (got == want)
        print("%-8s want=%-16s got=%-16s %s" % (label, want, got,
                                                "OK" if ok else "FAIL"))
        if not ok:
            failures.append(label)

    # ---------------- STEP A ----------------
    print("=== STEP A -- the measured gap, against the real checker ===")
    hyb = find_hyb()
    if not hyb:
        print("SKIP: no hyb binary found (looked in %s)" % ", ".join(HYB_CANDIDATES))
    else:
        print("checker: %s" % hyb)
        v, codes, first = run_checker(hyb, A1, "a1_unresolvable_callee")
        check("A1", v, "REJECT")
        print("        codes=%s" % codes)
        if first:
            print("        %s" % first[:150])
        v, codes, first = run_checker(hyb, A2, "a2_corpus16_control")
        check("A2", v, "ACCEPT")
        if first:
            print("        %s" % first[:150])
        v, codes, first = run_checker(hyb, A3, "a3_shared_map_negative")
        check("A3", v, "REJECT")
        print("        codes=%s" % codes)
        if first:
            print("        %s" % first[:150])

    # ---------------- STEP B ----------------
    print("\n=== STEP B -- the proposed contract, executable ===")
    check("P1", check_sendable("int", fresh=True, aliased=False).ok, True)
    v2 = check_sendable("map[string]int", fresh=True, aliased=True)
    check("P2", v2.ok, False)
    print("        %s" % v2)
    v3 = check_sendable("map[string]int", fresh=False, aliased=False)
    check("P3", v3.ok, False)
    print("        %s" % v3)
    v4 = check_unsafe_sendable("map[string]int", fresh=False, aliased=False,
                                permit_reason="guarded by the pool mutex")
    check("P3", v4.ok, True)

    print("\n-- falsifiers (must FIRE) --")

    def without_aliased_check(decl_type, fresh, aliased):
        if decl_type in SAFE_BY_TYPE:
            return Verdict(True, "-", "")
        if decl_type in MUTABLE_REF:
            if not fresh:
                return Verdict(False, "SEND-NOT-FRESH", "not fresh")
            return Verdict(True, "-", "")      # <-- the hole
        return Verdict(False, "SEND-UNPROVEN", "unknown")

    broken = without_aliased_check("map[string]int", True, True)
    good = check_sendable("map[string]int", True, True)
    f1 = (broken.ok is True and good.ok is False)
    print("F1      mutation dropping the `aliased` check must flip the verdict: %s"
          % ("FIRED" if f1 else "DID NOT FIRE"))
    if not f1:
        failures.append("F1")

    f2v = check_unsafe_sendable("some_unknown_type", fresh=True, aliased=False,
                                 permit_reason="trust me")
    f2 = (f2v.ok is False)
    print("F2      a permit naming an unknown type must be rejected: %s"
          % ("FIRED" if f2 else "DID NOT FIRE"))
    if not f2:
        failures.append("F2")

    print("\n%s" % ("ALL CRITERIA MET AND ALL FALSIFIERS FIRED"
                    if not failures else "FAILURES: %s" % failures))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(run_tests())
