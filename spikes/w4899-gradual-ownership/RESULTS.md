# Spike Results: W-4899 (Issue #4899)

## Summary

Every pre-registered expectation was met exactly.

- **Corpus 18 CLEAN, corpus 02 flagged.** The mutex witness model
  separates the two corpus anchors precisely along the line the
  corpus itself pre-registered: 18's declared discipline is backed
  by a real lock (16 guarded mutations, 0 violations), while 02's
  `managed(..., "mutex", ...)` declaration names a "runner mutex"
  that does not exist in the program - all 8 extracted task
  mutations of `counts` are unguarded, each blaming
  `02-shared-map-managed.hy:70`. The witness turns 02's honesty
  note ("can still panic at runtime") into a deterministic verdict
  with exact blame, which is the proposal's core promise.
- **Adversarial fixtures:** wrong mutex (fx1) and escaped
  reference mutated after exit (fx2) are each detected with exact
  `file:line` blame on the fixture's managed declaration. The
  actor fixture (fx3) is DECLINED - the category is not wired in
  this spike - so Gate 2 as written (all 3 fixtures) is **not**
  claimed; the scoped result is 2/2 on the mutex-applicable
  fixtures.
- **Gate 1:** the zero-cost leg holds in the model (pure program
  lowers identically with witnesses on or off, 0 witness ops).
  The <25% Go overhead leg is **NOT MEASURED** (no `hy-emit`
  integration, no Go toolchain in this environment).
- **Gate 3 falsification fires.** Only 3 of 12 idiomatic interop
  shapes are SEALED; the not-sealed share is 75%, far above the
  issue's >20% threshold. The failure boundary: entry/exit
  freeze-digest sealing delivers the full guarantee only for pure
  value shapes (scalars, strings, all-scalar struct values). Any
  shape that carries a reference across the frontier is at best
  EXIT-ONLY (the digest proves the exit instant; retained
  references mutate silently afterwards), and shapes that erase
  the static type (`any`, behavioral interfaces), hide state
  behind a pointer field, or involve callbacks/channels are
  UNSEALABLE without deep-copy or reflection.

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

Run 2026-11-30, Python 3.12.3, standard library only.
`python3 witness_model.py`:

```
tests/checker-corpus/02-shared-map-managed.hy:70 managed "mutex" ticket CORPUS-02 -> VIOLATIONS (guarded mutations: 0, witness ops: 25, schedules: 3, violation sets equal: True)
  R1-unguarded: mutation of counts at line 62 (task tally#0) blames .../02-shared-map-managed.hy:70
  ... (8 violations total: tasks tally#0..#3, loop unroll x2, all line 62, all blaming line 70)
tests/checker-corpus/18-pool-shared-struct-managed.hy:80 managed "mutex" ticket CORPUS-18 -> CLEAN (guarded mutations: 16, witness ops: 67, schedules: 3, violation sets equal: True)
fixtures/fx1-wrong-mutex.hy:27 managed "mutex" ticket FX1 -> VIOLATIONS (guarded mutations: 0, witness ops: 7, schedules: 3, violation sets equal: True)
  R1-unguarded: mutation of a at line 21 (task worker#0) blames .../fx1-wrong-mutex.hy:27
fixtures/fx2-escaped-after-exit.hy:25 managed "mutex" ticket FX2 -> VIOLATIONS (guarded mutations: 1, witness ops: 10, schedules: 3, violation sets equal: True)
  R2-post-exit: mutation of stats at line 32 (task main) blames .../fx2-escaped-after-exit.hy:25
fixtures/fx3-actor-two-tokens.hy:16 managed "actor" ticket FX3 -> DECLINED (guarded mutations: 0, witness ops: 0, schedules: 3, violation sets equal: None)
```

`python3 interop_matrix.py`: SEALED 3 (int, string, all-scalar
struct value), EXIT-ONLY 3 (byte slice, map, pointer to
scalar-field struct), UNSEALABLE 6 (struct with pointer field,
`any` holding pointer, `any` holding value, io.Writer, callback,
channel). Not-sealed share 9/12 = 75% > 20% threshold:
falsification criterion fires. All three defeat demonstrations
behave as registered (value seal holds; map in-window mutation
detected, post-exit mutation silent; `any`-pointer shallow-digest
miss). Output ends `ALL CHECKS PASSED`.

`python3 witness_model.py --bench` (Python cost-shape proxy, NOT
the Gate 1 number; timing varies by run): raw mutation
77.1 ns/op, guarded 130.8 ns/op in the recorded run - three
bookkeeping steps (held-set lookup, epoch compare, counter
increment) per guarded mutation. The corresponding model op
counts are deterministic: corpus 18 emits 67 witness ops around
16 guarded mutations.

Unit tests: 17 ran, all passed (`python3 -m unittest discover
-s tests`), including the exact blame lines, the fx1 held set
naming the wrong mutex (`l.mu`), the fx2 escape being the only
violation while the in-block guarded mutation stays clean, the
fx3 DECLINED verdict, schedule invariance on all four analyzed
programs, and the Gate 1 identical-lowering test on fx0.

Neighboring repo suites (the spike adds files only under
`spikes/w4899-gradual-ownership/`; no existing file is touched):
`tools/test_managed_gate.py` 27/27 OK,
`tools/test_check_guarantees.py` 25/25 OK,
`tools/test_check_corpus_census.py` 21/21 OK.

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
