# W-4997 spike preregistration: fixed-rate channel cycles

Issue: https://github.com/limitlessprojects/Go-Hybrid/issues/4997

## Question

For a closed two-stage feedback cycle with fixed token rates, can a compiler:

1. derive a minimal repetition vector;
2. find and certify a repeating firing word whose every prefix has enough
   input and output capacity;
3. lower the channels to bounded FIFO rings without changing token order; and
4. reject an unbalanced graph, an under-capacity plan, or a malformed
   certificate before emitting a loop?

## Pre-registered scope

- Two pure, terminating stages form one cycle:
  stage A consumes feedback tokens and emits data tokens; stage B consumes
  data tokens and emits feedback tokens.
- Every channel has one producer and one consumer. `select`, close, external
  I/O, cancellation, shared mutable state, and data-dependent rates are out of
  scope.
- A stage consumes and emits all of its declared tokens on every firing.
- Tokens are integer payloads with FIFO ordering. The spike uses a two-sample
  swap in A and a three-sample rotation in B so transformations are observable.
- The certificate records stage rates, initial occupancies, firing counts,
  firing word, and per-edge capacity. A checker replays the word independently
  and verifies nonnegative occupancy, capacity, balanced consumption, and the
  return to initial occupancy.

## Hypotheses

**H1, repetition vector.** For the issue fixture, rates
`A(feedback=2,data=2)` and `B(data=3,feedback=3)` require exactly three A
firings and two B firings per steady-state cycle. Four initial feedback tokens
admit the word `AABAB`; three tokens admit no word even though the rate
equations balance.

**H2, certificate completeness.** The checker accepts every valid prefix of a
compiled schedule and rejects a missing input token, an output-capacity
overflow, a wrong final occupancy, a wrong firing count, or a capacity smaller
than the schedule's observed maximum occupancy.

**H3, token equivalence.** Running 100 repetitions of the certified word through
bounded integer rings produces the same feedback/data token sequences as an
independent FIFO interpreter for distinct initial tokens. The test also checks
that ring payload storage does not allocate during the steady-state run.

**H4, bounded generalization.** Over deterministic random rate combinations,
the compiler either returns a certificate that its independent checker accepts
or returns a named no-schedule/unbalanced error. It does not accept an invalid
certificate or panic. Fuzzed certificate fields are always rejected or safely
checked.

## Falsifiers

The lowering is invalid if any admitted prefix underflows or overflows, the
final occupancy differs from the initial occupancy, a smaller legal capacity
is rejected as valid, token ordering differs from the reference, the accepted
schedule allocates payload storage on every period, or any randomized case
accepts a certificate the independent checker rejects.

An ordinary channel implementation winning on throughput would be a useful
cost finding, not a correctness failure. This spike does not claim compiler
integration or throughput.

## Implementation plan

1. Add a stdlib-only Go module with graph/rate validation, schedule search,
   certificate checking, ring buffers, a reference FIFO interpreter, and a
   small deterministic random corpus.
2. Pre-register these tests before running them, then append exact counts,
   allocations, limitations, and a go/no-go recommendation here.

AI assistance: implementation, tests, and measurements will be prepared with
Codex for the submitting GitHub account.
