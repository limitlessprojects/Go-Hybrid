# W-4899 spike: gradual-ownership witness model for the mutex category, plus the interop falsification matrix

Issue: [#4899](https://github.com/limitlessprojects/Go-Hybrid/issues/4899)
(Wildcard Track) - "Sound Gradual Ownership: compile
`managed("...", category)` into per-value runtime contract witnesses
instead of a soundness black hole."

## Scope of this spike (one category, honestly bounded)

The full proposal wires four witness categories (`mutex`, `actor`,
`interop`, `atomic`/`finalizer`) into `hy-emit`. That is a multi-week
compiler feature. This spike does the review-sized piece the issue's
own gate structure rewards:

- **Mutex witness, end to end as an executable model.** A small
  analyzer (`witness_model.py`, Python 3 stdlib only) reads real
  `.hy` sources, finds `managed(..., "mutex", ...)` frontiers,
  extracts the managed bindings, their guard mutexes, task spawns,
  lock/unlock/mutation ops, and escapes, then simulates task
  interleavings against the witness contract:
  - **R1 (lockset):** a mutation of a managed binding is legal only
    while the mutating task holds that binding's guard mutex (the
    `sync.mutex` field of its struct). Holding a *different* mutex
    does not satisfy the rule. A binding with no guard mutex in code
    can never satisfy it.
  - **R2 (owner epoch):** the frontier exit bumps the epoch; any
    mutation after exit is a violation.
  - **R3 (escape seal):** a reference stashed outside the block is
    tracked; mutating through it after exit is an R2 violation that
    names the escape site.
  - Every violation blames the exact `file:line` of the `managed`
    declaration, parsed from the source - the deterministic blame
    the proposal promises instead of `go test -race`.
  - Guardedness of a mutation depends only on the mutating task's
    own op prefix (locks are per-task state in this model; blocking
    contention is not modeled), so detection is schedule
    independent. The simulator still runs three schedules
    (spawn-order, reverse, round-robin) and the tests assert the
    violation sets are identical.
  - Loop bodies are unrolled twice when extracting ops; violation
    *counts* scale with that bound, violation *existence* does not.
- **The issue's two corpus anchors**, read from the repo itself:
  `tests/checker-corpus/02-shared-map-managed.hy` and
  `tests/checker-corpus/18-pool-shared-struct-managed.hy`.
- **Three adversarial fixtures** (`fixtures/`), written in the
  corpus idiom: wrong mutex held (fx1), escaped reference mutated
  after exit (fx2), actor state touched by two task tokens (fx3).
  Only the mutex category is wired, so fx3's expected verdict is
    DECLINED (not measured) - reported as such, never as passed.
- **Gate 3 falsification matrix** (`interop_matrix.py`): 12
  idiomatic Go interop shapes that could cross a
  `managed(..., "interop")` frontier, each classified SEALED /
  EXIT-ONLY / UNSEALABLE by a stated decision rule over
  frontier-visible facts (static type known? all reachable mutable
  state digestible? callee may retain a reference? callback or
  channel involved?), with three executable demonstrations of the
  defeat mechanisms. The issue's falsification threshold is
  >20% of cases defeating sealing.
- **Gate 1, the leg a model can settle:** for a pure program with
  no `managed` block (fx0), the lowered op stream with witnesses
  on is identical to witnesses off, and the witness-op count is 0.
  The `<25%` wall-clock overhead leg against plain Go is **not
  measured**: it needs the `hy-emit` integration and a Go
  toolchain, and this environment has no Go toolchain. A Python
  micro-benchmark of the guard's per-mutation bookkeeping is
  included as a cost *shape* proxy and labeled as such; it is not
  the Gate 1 number.

## Run

```bash
python3 witness_model.py            # corpus anchors + fixtures verdicts
python3 witness_model.py --json     # witness-count report (see below)
python3 witness_model.py --bench    # Python cost-shape proxy (not Gate 1)
python3 interop_matrix.py           # Gate 3 matrix + demonstrations
python3 -m unittest discover -s tests -v
```

Python 3 standard library only. No Hybrid language or compiler
change; nothing outside this directory is touched.

## Witness counts and `tools/managed_gate.py`

`witness_model.py --json` emits, per analyzed file, the managed
block's `file:line`, category, verdict, violation count, and
guarded-mutation count - the evidence fields the issue's
cost-honesty section wants recorded in a v2 `managed_gate.py`
baseline. The spike does not modify `tools/managed_gate.py` or its
v1 baseline; it only shows the shape of the evidence a v2 schema
would carry.

## What this spike does not claim

- No `hy-emit` code generation, no `runtime/go` helpers, no
  task-token threading. The witness is a *model* of the proposed
  semantics, executed over extracted op traces - it validates the
  contract design and the blame mechanics, not a shipped feature.
- The extractor is a narrow line-based reader for the corpus
  idiom (struct-field mutexes, `task` spawns, index/field
  mutations). Idioms outside it (standalone mutex variables,
  mutations through multi-hop aliases, method-value escapes) are
  outside the model; a binding whose guard the extractor cannot
  identify is treated as unguarded, which is the conservative
  direction.
- Reads are not guarded by the model; the fixtures and the
  proposal's Gate 2 are mutation-focused. Racy reads are a stated
  remainder, not a solved problem.
- Categories `actor`, `atomic`, `finalizer`, `interop` have no
  witness in this spike. `interop` is studied only through the
  Gate 3 falsification matrix.
