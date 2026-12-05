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

## Results

### Repetition vector and exhaustive firing-word search

For the issue fixture, `A(feedback=2, data=2)` and
`B(data=3, feedback=3)` reduce to **3 A firings and 2 B firings**. There are
exactly ten words containing three As and two Bs. With four initial feedback
tokens, `AABAB` is the only word whose every prefix has enough input and whose
final occupancy returns to `(feedback=4, data=0)`. With three initial tokens,
none of the ten words is legal. The compiled certificate records the exact
peak capacities, both four tokens.

### Independent certificate replay

The verifier independently walks the stored word and rejects:

- unknown stages;
- negative capacities or initial occupancy;
- an initial occupancy above capacity;
- a word with too few or too many firings;
- input underflow at any prefix;
- data or feedback output overflow;
- a final occupancy different from the starting occupancy; and
- rates whose production and consumption vectors do not balance.

Every accepted randomized certificate was also replayed through
`RequiredCapacities`; the certificate's capacities matched the independently
observed peaks.

### Ring lowering versus a FIFO interpreter

Stage A pops two feedback tokens and emits them swapped; stage B pops three
data tokens and emits them rotated. Starting from the distinct feedback tokens
`[41,43,47,53]`, 100 repetitions through the bounded integer rings produced the
same final token sequences and the same token-operation trace hash as an
independent slice-based FIFO interpreter.

The ring runner performs allocation during construction only. The measured
steady-state period result over five benchmark runs was **417.1-436.3 ns/op**
(median **426.3 ns/op**), **0 B/op**, and **0 allocs/op**. `AllocsPerRun` also
reported zero.

### Randomized and fuzz evidence

The deterministic randomized corpus ran **10,000 rate combinations** with
different initial-token bounds:

- **331** produced certificates; every certificate passed the independent
  verifier and exact-capacity check;
- **9,607** were unbalanced and rejected before scheduling;
- **62** were balanced but had no schedule within their initial-token bound;
- **0** invalid certificates were accepted.

The certificate fuzzer completed **147,719 executions** with no panic, crash, or
hanging case. The short fuzz run only establishes robustness for the generated
input domain; it is not an exhaustive proof over arbitrary 64-bit schedules.

### Verification commands and environment

Run from this spike directory:

```sh
go test ./... -v
go test -race ./...
go vet ./...
go test -cover ./...
go test -run '^$' -bench BenchmarkRunnerPeriod -benchmem -count=5
go test -run '^$' -fuzz FuzzVerifyNeverPanics -fuzztime=5s
```

Observed on Go 1.27.4 linux/amd64:

- unit suite: pass;
- race detector: pass in 1.154 s;
- `go vet`: pass;
- statement coverage: **79.5%**;
- benchmark: zero allocations in every run;
- scoped `gofmt -l` and `git diff --check`: clean.

The repository-pinned Go 1.26.9 binary was not installed in this environment.
The module declares Go 1.22 and uses no newer feature. No Hybrid compiler or
runtime behavior changed, so no compiler-suite result is claimed.

## Verdict

**M1 feasibility: pass for the admitted two-stage fixed-rate cycle.**

A compiler can derive the repetition vector, search a bounded firing word,
publish a certificate that an independent checker validates, and lower the
internal channels to fixed-size integer rings without changing token order for
the transformation fixture. The zero-allocation steady state supports taking
the lowering forward as an opt-in compiler experiment.

The spike does not establish that real Hybrid task groups fit the restrictions,
that the generated loop meets useful throughput, or that channel-based code can
always be replaced. A compiler follow-up should recover rates/stages from an
existing task network, emit source rather than an interpreter loop, and compare
end-to-end throughput and binary size against the normal goroutine path.

## Limitations

- Only one two-stage feedback cycle is modeled; arbitrary multi-stage SDF
  graphs, initial data tokens, select, close, cancellation, external I/O, and
  shared state remain open.
- Token transforms are supported only for the issue's exact A(2->2)/B(3->3)
  rates. General schedule certificates do not imply general transform support.
- Capacity is validated across one complete repetition. Repeated words may be
  useful only when every repetition starts in the declared initial state, as
  this one does.
- The benchmark measures the in-process ring loop, not a channel/goroutine
  baseline, generated Hybrid code, or end-to-end program throughput.

AI assistance: implementation, tests, measurements, and this write-up were
prepared with Codex for the submitting GitHub account.
