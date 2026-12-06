#!/usr/bin/env python3
"""interop_matrix.py - Gate 3 falsification leg for issue #4899.

Gate 3 asks: does opaque Go-interface aliasing defeat interop
boundary sealing (entry/exit freeze-digest, no deep-copy, no
reflection) on >20% of idiomatic cases? If so, publish the failure
boundary and the counterexample matrix as the learning.

Decision rule (registered in RESULTS.md before running). A shape
is classified from frontier-visible facts only:

  static_known   the concrete type is known at the frontier
                 (False for `any` and behavioral interfaces)
  digestible     every reachable mutable byte can be enumerated
                 for an entry/exit digest without reflection
  retainable     the callee can keep a reference and mutate after
                 the frontier exits
  opaque         a callback or channel crosses, so effects are
                 not confined to the frontier window

  UNSEALABLE  if not static_known, or opaque, or not digestible
  EXIT_ONLY   if digestible but retainable (the exit digest proves
              the state at the exit instant only; later mutation
              through the retained reference is silent)
  SEALED      otherwise (pure value shapes: no shared mutable
              state crosses, so the guarantee is complete)

SEALED is the only outcome that delivers the proposal's boundary
guarantee; EXIT_ONLY and UNSEALABLE both defeat sealing as
specified. The falsification threshold is a not-sealed share
strictly above 20% of the registered case set.

Python 3 standard library only.
"""

import hashlib
import sys

CASES = [
    {"name": "int passed by value",
     "shape": "fn(int)",
     "static_known": True, "digestible": True, "retainable": False,
     "opaque": False,
     "note": "no heap state crosses; the callee cannot reach the caller's copy"},
    {"name": "string passed by value",
     "shape": "fn(string)",
     "static_known": True, "digestible": True, "retainable": False,
     "opaque": False,
     "note": "immutable bytes; a retained string cannot be mutated at all"},
    {"name": "struct value, all scalar fields",
     "shape": "fn(struct{a, b int})",
     "static_known": True, "digestible": True, "retainable": False,
     "opaque": False,
     "note": "fieldwise digest is complete; the copy is the whole state"},
    {"name": "byte slice argument",
     "shape": "fn([]byte)",
     "static_known": True, "digestible": True, "retainable": True,
     "opaque": False,
     "note": "exit digest catches in-window writes; a retained slice mutates silently after exit"},
    {"name": "map argument",
     "shape": "fn(map[string]int)",
     "static_known": True, "digestible": True, "retainable": True,
     "opaque": False,
     "note": "maps are references in Go; retention is the idiomatic case"},
    {"name": "pointer to struct, scalar fields only",
     "shape": "fn(*struct{a int})",
     "static_known": True, "digestible": True, "retainable": True,
     "opaque": False,
     "note": "pointee digest is complete at exit; the pointer itself escapes"},
    {"name": "struct value containing a pointer field",
     "shape": "fn(struct{p *int})",
     "static_known": True, "digestible": False, "retainable": True,
     "opaque": False,
     "note": "a shallow digest over the struct misses pointee mutation entirely"},
    {"name": "any holding a pointer",
     "shape": "fn(any) where any = *T",
     "static_known": False, "digestible": False, "retainable": True,
     "opaque": False,
     "note": "dynamic type erased; no digest is possible without reflection"},
    {"name": "any holding a value",
     "shape": "fn(any) where any = T",
     "static_known": False, "digestible": False, "retainable": False,
     "opaque": False,
     "note": "even a value cannot be digested: its type, hence its layout, is unknown at the frontier"},
    {"name": "behavioral interface (io.Writer)",
     "shape": "fn(io.Writer)",
     "static_known": False, "digestible": False, "retainable": True,
     "opaque": False,
     "note": "state lives behind methods; nothing enumerable exists to digest"},
    {"name": "callback supplied by the caller",
     "shape": "fn(func() int)",
     "static_known": True, "digestible": False, "retainable": True,
     "opaque": True,
     "note": "the callee may store the func and invoke it after exit; captured state is not at the frontier"},
    {"name": "channel argument",
     "shape": "fn(chan T)",
     "static_known": True, "digestible": False, "retainable": True,
     "opaque": True,
     "note": "values in flight cross after exit by design; there is no exit instant for a channel"},
]

FALSIFICATION_THRESHOLD = 0.20


def classify(case):
    if not case["static_known"] or case["opaque"] or not case["digestible"]:
        return "UNSEALABLE"
    if case["retainable"]:
        return "EXIT_ONLY"
    return "SEALED"


def digest(state):
    return hashlib.sha256(repr(sorted(state.items())).encode()).hexdigest()


def demo_value_sealed():
    """A by-value argument: the callee's writes land on its copy.
    Nothing the callee does can reach the caller's state, so the
    seal is complete by construction."""
    caller = 41

    def callee(x):
        x += 1
        return x

    callee(caller)
    return caller == 41


def demo_map_exit_only():
    """A retained map: the exit digest detects in-window mutation,
    but a post-exit mutation through the retained reference changes
    the state with no further witness event - silent by design."""
    shared = {"count": 1}
    entry = digest(shared)
    retained = shared          # the callee keeps the reference
    retained["count"] = 2      # in-window mutation
    exit_digest = digest(shared)
    in_window_detected = exit_digest != entry
    retained["count"] = 3      # post-exit mutation through the alias
    post_exit_silent = digest(shared) != exit_digest  # state moved,
    # and no frontier remains to observe it
    return in_window_detected, post_exit_silent


def demo_any_pointer_shallow_miss():
    """An `any` cell holding a pointer: without reflection the only
    available digest is over the cell itself (type tag + identity),
    which does not move when the pointee mutates."""
    pointee = {"field": 1}
    cell = {"type": "*T", "id": id(pointee)}

    def shallow_digest(c):
        return hashlib.sha256(f"{c['type']}:{c['id']}".encode()).hexdigest()

    before = shallow_digest(cell)
    pointee["field"] = 99
    return shallow_digest(cell) == before  # True = the miss happened


def main():
    counts = {"SEALED": 0, "EXIT_ONLY": 0, "UNSEALABLE": 0}
    for c in CASES:
        v = classify(c)
        counts[v] += 1
        print(f"{v:10s}  {c['name']}  ({c['shape']}) - {c['note']}")
    total = len(CASES)
    not_sealed = total - counts["SEALED"]
    share = not_sealed / total
    print(f"\ncases: {total}, SEALED {counts['SEALED']}, "
          f"EXIT_ONLY {counts['EXIT_ONLY']}, UNSEALABLE {counts['UNSEALABLE']}")
    print(f"not-sealed share: {not_sealed}/{total} = {share:.0%} "
          f"(falsification threshold >{FALSIFICATION_THRESHOLD:.0%})")
    print(f"Gate 3 falsification criterion fires: "
          f"{share > FALSIFICATION_THRESHOLD}")
    v = demo_value_sealed()
    iw, pe = demo_map_exit_only()
    miss = demo_any_pointer_shallow_miss()
    print(f"\ndemonstrations: value sealed holds: {v}; "
          f"map in-window detected: {iw}, post-exit silent: {pe}; "
          f"any-pointer shallow-digest miss: {miss}")
    ok = (v and iw and pe and miss
          and share > FALSIFICATION_THRESHOLD)
    print("ALL CHECKS PASSED" if ok else "CHECKS FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
