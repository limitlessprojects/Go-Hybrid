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
