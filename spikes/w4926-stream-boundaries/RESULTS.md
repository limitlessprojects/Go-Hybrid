# W-4926 spike preregistration: buffer-independent stream kernels

Issue: https://github.com/limitlessprojects/Go-Hybrid/issues/4926

## Question

Can a small finite-state stream kernel publish and check a boundary-independence
contract: arbitrary partitioning of the same input into adjacent callback
buffers must preserve emitted values, their order, and the residual state?

## Pre-registered scope

- Finite input and output alphabets represented as bytes.
- A deterministic state is a small unsigned integer.
- Each input symbol advances exactly one state transition and emits zero or one
  output symbol.
- Empty callbacks have no effect.
- No flush output, lookahead, time, external I/O, shared state, or unbounded
  state is modeled in this milestone.
- Batch execution and callback-split execution are compared by exact output
  order and exact final state.

## Hypotheses

**H1, exhaustive issue reproduction.** For all binary inputs of lengths 1-8 and
every nonempty partition into adjacent nonempty blocks, the phase-carrying
3:1 decimator matches `samples[::3]` and final phase. That is exactly 43,690
input/partition cases.

**H2, reset-at-callback rejection.** A reset-phase variant differs from the
batch oracle and the checker returns the shortest replayable witness in
callback-block form. A single-callback partition remains valid.

**H3, empty callbacks.** Inserting any number of empty callbacks between every
nonempty block does not change outputs or state.

**H4, block-size reality.** A 48,000-sample ramp produces the same emitted
sequence and final phase under block widths 96, 127, 128, and 1,024 when phase
is carried. One-call batch is the oracle. The result must not rely on widths
divisible by the emission period.

**H5, finite-transducer checker.** For a supplied finite transducer, exhaustive
bounded checking either accepts every tested sequence/partition pair or returns
a concrete counterexample that the independent executor reproduces. Fuzzed
transducer fields and sequence partitions do not panic.

## Falsifiers

The design is invalid if any carry-phase batch comparison differs, a reset-phase
case is accepted, empty callbacks alter state/output, a non-divisible block
width changes carry-phase output, the shortest witness does not reproduce, or
the checker accepts a sequence/partition whose direct execution differs.

Accepting only the known decimator while failing to emit a focused diagnostic
for a reset variant would also be insufficient. This spike does not claim
source-to-transducer extraction or support for filters with lookahead and
unbounded state.

## Implementation plan

1. Add a stdlib-only Go module with a finite-transducer interface, batch and
   split executors, exhaustive partition enumeration, proof certificates, and
   shortest witness capture.
2. Reproduce the 43,690-case count, ramp block-width experiment, and fuzz the
   checker before opening the evidence PR.

AI assistance: implementation, tests, and measurements will be prepared with
Codex for the submitting GitHub account.

## Results

### Exhaustive issue reproduction

The phase-carrying 3:1 decimator was executed against every binary input of
length 1-8 and every nonempty adjacent-block partition. The checker completed
exactly **43,690 cases** with no output or final-state mismatch. Batch and split
paths use separate executors rather than one helper calling itself.

### Reset-phase witness

The reset-at-each-callback variant was rejected. The first shortest witness is
two symbols split into two blocks:

```text
input:  [0] | [0]
batch:  output [0], final phase 2
reset:  output [0 0], final phase 1
```

`[0] | [1]` and other two-symbol partitions also expose the same restart bug;
`[0] | [0]` is lexicographically the first in this checker. The carry executor
matches the batch oracle for the witness, so the witness is replayable and
does not depend on resetting the verifier.

Empty callbacks inserted between nonempty blocks changed neither output nor
state in the targeted test.

### Ramp block-size reproduction

For a 48,000-sample alternating ramp, the carry-phase path emitted the batch
answer of **16,000 samples**, final phase 0, for every tested width. The reset
path reproduced the proposal's counts:

| Block width | Carry emissions | Reset emissions |
|---:|---:|---:|
| 96 | 16,000 | 16,000 |
| 127 | 16,000 | 16,252 |
| 128 | 16,000 | 16,125 |
| 1,024 | 16,000 | 16,031 |

This includes widths that are not divisible by the emission period, which the
divisible-only test would miss.

### Finite-transducer checker

The bounded checker validates states, alphabet columns, transitions, and
outputs; enumerates all binary sequences and partitions; runs independent batch
and split executors; and returns the input, blocks, wanted result, and actual
result on the first mismatch. `VerifyWitness` replays that artifact.

For **500 deterministic random transducers** of 1-4 states:

- the carry executor matched every partition for all 500 machines, as expected
  from deterministic state threading;
- the reset executor was rejected for 311 machines and happened to preserve
  the observable result for 189 machines with no relevant emissions/state;
- every returned reset witness used the same input and block boundaries that
  produced the mismatch.

The fuzzer completed **12,261 executions** in 5 seconds with no panic, crash, or
hang. The slower execution rate reflects exhaustive sequence/partition search
inside each fuzz case, not a throughput claim.

### Verification commands and environment

Run from this spike directory:

```sh
go test ./... -v
go test -race ./...
go vet ./...
go test -cover ./...
go test -run '^$' -fuzz FuzzCheckNeverPanics -fuzztime=5s
```

Observed on Go 1.27.4 linux/amd64:

- unit suite: pass;
- race detector: pass in 1.690 s;
- `go vet`: pass;
- statement coverage: **85.0%**;
- scoped `gofmt -l` and `git diff --check`: clean.

The repository-pinned Go 1.26.9 binary was not installed in this environment.
The module declares Go 1.22 and uses no newer feature. No Hybrid compiler or
runtime behavior changed, so no compiler-suite result is claimed.

## Verdict

**M1 feasibility: pass for a finite, carry-state transducer with bounded input
and output alphabets.**

The exact proposal corpus and the non-divisible ramp widths are reproduced. A
reset implementation is rejected with a short replayable callback-boundary
witness, while carrying residual state preserves outputs and order. This is a
useful standalone diagnostic target and supports adding an opt-in contract to
the checked stream-kernel subset.

The important caveat is that state threading makes the carry path
compositional by construction for any deterministic finite transducer. The
research value is therefore in source-to-transducer extraction, the generated
contract/diagnostic, and rejecting implementations that secretly restart or
otherwise fail to preserve the declared residual state.

## Limitations

- The checker consumes an already extracted finite transducer. It does not
  parse or prove equivalence of a Hybrid kernel body or generate production
  diagnostics.
- At most one output per input symbol is modeled. Flush output, lookahead,
  filters with delayed samples, non-finite state, dynamic allocation, external
  I/O, cancellation, and arbitrary DSP graphs remain open.
- Random carry acceptance is expected from the model and is not evidence that a
  real source kernel implements the model faithfully.
- The exhaustive test is bounded to length eight; it is not a proof over all
  streams. For a finite monoid, a checked composition table could discharge
  that bound, but this spike does not construct one.

AI assistance: implementation, tests, measurements, and this write-up were
prepared with Codex for the submitting GitHub account.
