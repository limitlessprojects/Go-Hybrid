# W-5091 Spike — Defaultability and Definite Initialization

**Proposal:** [#5091](https://github.com/limitlessprojects/Go-Hybrid/issues/5091)  
**Spike status:** hypotheses pre-registered before implementation or measurement.  
**Scope:** an isolated reference model. This directory is not production compiler code and does not claim that Hybrid's checker has been changed.

## Question

Can replacing implicit `N5` zero-map allocation with a defaultability judgment plus definite-initialization analysis be both sound and precise for an admitted control-flow fragment?

The proposed type rule is:

- primitives, `option[T]`, empty slices, and zero-length arrays are defaultable;
- maps, function values, and Hybrid interfaces are nondefaultable;
- arrays and structs are defaultable only when every value that must exist is defaultable;
- a payload-carrying enum is nondefaultable;
- channel defaultability is kept as an explicit policy switch because #5091 leaves the M1 decision open.

The proposed flow rule is: a nondefaultable binding is readable only on paths where every predecessor initialized it. Branch exits are intersected as sets of possible initialization states; loop headers are solved to a fixed point; returned paths do not contribute to the fallthrough state.

## Pre-registered hypotheses

| ID | Hypothesis | Pass threshold | Falsifier |
|---|---|---|---|
| P1 | Defaultability is computed correctly for a table of primitive, map, function, interface, option, slice, array, struct, enum, alias, and recursive cases. | 100% agreement on every hand-derived case, including the `option`-terminated recursive case. | Any single table disagreement, or a cycle-dependent declaration accepted without an external defaultable leaf. |
| P2 | The definite-initialization checker agrees with an independent exhaustive path oracle on deterministic generated control-flow programs. | 0 unsound accepts among at least 10,000 generated programs; false-reject rate at most 5%, then inspected for causes. | One accepted program has a reachable path that reads a nondefaultable binding before initialization, or the false-reject threshold is exceeded. |
| P3 | Accepted generated programs are emitted as ordinary Go without N5 auto-allocation and execute without a nil-map panic for every branch/loop outcome in the generated test window. | 100% of sampled accepted programs build, and every exercised path exits normally. | Any accepted program panics on a nil map, or the generated Go does not build. |
| P4 | Each load-bearing analysis rule is observable: weakening branch joins, loop fixed points, or use-before-initialize checks makes the fixture suite fail. | Three independent mutation tests fail in the weakened mode and pass in the real checker. | A weakened implementation still passes its targeted test. |

## Measurement plan

- The generated corpus will use only map-valued bindings because `map[K]V` is nondefaultable under the proposal and gives a direct Go runtime oracle: writing to an uninitialized map panics.
- Program generation will be deterministic from fixed seeds. The generator will include straight-line code, nested conditionals, early returns, and bounded loops.
- The oracle will enumerate reachable execution paths independently from the fixed-point analyzer. Loop enumeration will be closed over the finite set of initialization states, not truncated by an arbitrary low trip count.
- Live-Go validation will sample accepted programs, emit one Go program containing their functions, and invoke every reachable branch combination and loop trip count in the generated window.
- Tests will not modify compiler source or claim production readiness.

## Cost accounting

- This spike implements type-defaultability and binding-level initialization only. It does not implement field-by-field construction, slice/array constructors, checked map reads, foreign-boundary contracts, generic instantiation, or a Hybrid parser.
- It tests whether the core idea is sound and precise, not how many corpus files would need migration.
- An optimistic result still leaves the expensive parts named in #5091 untouched: a real parser/checker integration, effect summaries, closures, interfaces, FFI, diagnostics, and corpus migration.

## Raw results

Pending. This file will be updated after the pre-registered checks are run.
