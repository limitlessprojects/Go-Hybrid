# W-5103 spike preregistration: sorted-slice order descriptors

Issue: https://github.com/limitlessprojects/Go-Hybrid/issues/5103

## Question

Can a Go producer and Rust consumer preserve both binary64 bits and the order
relation used to arrange a borrowed slice? Can a descriptor-bearing handoff
reject a consumer expecting a different order before lookup, while compatible
pairs search the original backing slice without copying or re-sorting?

## Pre-registered scope

- Two named binary64 orders:
  - `GoCmp`: Go `cmp.Compare`, where NaN compares below every non-NaN and two
    NaNs compare equal, and signed zeros compare equal.
  - `IeeeTotal`: Rust `f64::total_cmp`, including signed zeros and the sign and
    payload ordering of NaNs.
- A fixed set of 13 bit patterns exercises negative and positive infinity,
  finite values, subnormals, signed zeros, and multiple NaN encodings.
- Enumerate every ordered input run of length zero through three from those 13
  encodings. This is 1 + 13 + 169 + 2,197 = 2,380 runs.
- The Go producer sorts each run under one named order and writes the original
  bit patterns plus the order descriptor. The Rust consumer reads that same
  corpus without deserializing through a different float representation.
- Unchecked cross-order lookup is measured but never presented as a safe path.
  The checked path requires a matching descriptor, verifies the adjacent-key
  invariant once when necessary, and then binary-searches the borrowed keys.
- A generated Rust type-bound shows that the Go-order lookup cannot consume an
  `IeeeTotal` sorted view at compile time. The positive pairing compiles.

## Hypotheses

**H1, exact bits and native sort.** Both producers preserve every supplied
64-bit pattern, and the Rust consumer's order implementation agrees with the
native producer's adjacent comparisons for every matching corpus.

**H2, wrong order is observable.** Searching a run sorted under the other order
with an unchecked Rust lookup misses stored keys in a nonzero number of cases,
while valid target-order keys and two absent probe keys remain distinguishable.

**H3, descriptor plus one invariant check is sufficient.** For every
cross-descriptor corpus whose same backing slice is nondecreasing under the
target order, the checked handoff accepts it and every stored-key lookup finds
a comparator-equal element. Every corpus that violates the invariant is
rejected.

**H4, compile-time pairing.** A Rust lookup binding parameterized for `GoCmp`
accepts `Sorted<GoCmp>` and fails to compile for `Sorted<IeeeTotal>`. No runtime
descriptor alone is required to enforce the statically known side of the pair.

## Falsifiers

The design is invalid if any bit pattern changes, a checked matching corpus has
a stored-key miss, a nondecreasing same-backing corpus is rejected, a
non-monotone corpus is accepted, unchecked cross-order lookup never fails, the
negative Rust pairing compiles, or the positive pairing fails.

This spike does not claim the two orders are sufficient for all foreign
languages, that a user-defined/localized comparator is safe, or that ordinary
wrappers cannot provide the same protection at lower cost.

## Implementation plan

1. Add a descriptor-bearing binary corpus writer/reader and a real Rust
   consumer executable.
2. Generate all 2,380 runs, run both producer orders, and record checked and
   unchecked store/absent lookup counts.
3. Add Rust positive/negative compile tests and record exact totals, costs,
   limitations, and a go/no-go recommendation before opening the evidence PR.

AI assistance: implementation, tests, and measurements will be prepared with
Codex for the submitting GitHub account.
