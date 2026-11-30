# Spike Results: W-4899 (Issue #4899)

## Summary

(Pending the run - filled in below the pre-registration.)

## Pre-registered expectations (from the issue's gates, before running)

Scoped to the one wired category (`mutex`) plus the Gate 3
falsification leg, per the spike scope in README.md. Expectations
were written and committed before the implementation was run.

### Gate 2 leg (deterministic blame, mutex category)

- Corpus 18 (`tests/checker-corpus/18-pool-shared-struct-managed.hy`,
  managed decl at line 80): **CLEAN** - 0 violations. The worker
  locks `stats.mu` around every mutation; the declared discipline
  is backed by the code.
- Corpus 02 (`tests/checker-corpus/02-shared-map-managed.hy`,
  managed decl at line 70): **VIOLATIONS** - every task mutation of
  `counts` is unguarded. The block declares category `mutex` with
  reason "shards tallied under the runner mutex", but the program
  contains no lock operation at all, so no mutation can satisfy
  R1. Every violation blames line 70. (This is the corpus file's
  own pre-registered honesty note - "managed WITHOUT a lock on a
  shared map is still a Go runtime fatal" - restated as a witness
  verdict: the witness catches the declaration as unbacked.)
- fx1 (wrong mutex): exactly 1 violation, rule R1, held set names
  the ledger's mutex, blame `fixtures/fx1-wrong-mutex.hy:27`.
- fx2 (escaped after exit): exactly 1 violation, rule R2 via the
  escaped alias, blame `fixtures/fx2-escaped-after-exit.hy:25`;
  the worker's in-block guarded mutation stays clean.
- fx3 (actor, two task tokens): **DECLINED** - category not wired
  in this spike. Not a pass, not a fail: Gate 2 as written (all 3
  fixtures) is therefore **not claimed**; the scoped claim is the
  2 mutex-applicable fixtures, detected 2/2 with exact blame.
- Schedule invariance: identical violation sets under spawn-order,
  reverse, and round-robin schedules for every analyzed program.

### Gate 1 leg (zero cost on pure code)

- fx0 (pure, no managed block): lowered op stream with witnesses
  on is identical to witnesses off; witness-op count is 0.
- The `<25%` overhead leg against plain Go: **NOT MEASURED**
  (needs `hy-emit` integration and a Go toolchain; this
  environment has no Go toolchain). A Python bookkeeping-cost
  proxy is reported with its label, not as the gate number.

### Gate 3 leg (interop falsification)

Decision rule and 12-case set are registered in
`interop_matrix.py`. Registered expectation: SEALED 3/12,
EXIT-ONLY 3/12, UNSEALABLE 6/12, so the not-sealed share is
9/12 = 75%, above the issue's >20% falsification threshold -
i.e. the expectation is that the falsification criterion **fires**
and the deliverable is the failure boundary: sealing holds only
for pure value shapes; any shape that carries a reference across
the frontier, erases the static type, or involves a callback or
channel defeats the post-exit guarantee without deep-copy or
reflection.

## Raw results

PENDING - filled after the run, with the exact commands and
output.

## Falsification conditions

- Corpus 18 producing any violation, or corpus 02 producing none,
  falsifies the witness model's lockset rule as implemented.
- fx1 or fx2 escaping detection, or blaming any line other than
  the fixture's managed declaration, falsifies the blame
  mechanics.
- fx3 returning anything other than DECLINED falsifies the
  spike's scope discipline.
- A not-sealed share at or below 20% in the Gate 3 matrix would
  falsify the registered expectation above and reopen sealing as
  viable; the matrix rows and the decision rule are pinned by
  unit tests either way.

## Limits

See README.md, "What this spike does not claim". In short: an
executable model of the mutex witness semantics plus the Gate 3
matrix - not an `hy-emit` implementation, not the other three
categories, not the Go overhead number.
