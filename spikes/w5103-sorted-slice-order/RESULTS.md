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

## Results

### Exact-bit corpus and native matching orders

The complete corpus contains **2,380 runs**, **6,942 stored-key events**, and
two absent probes per run (**4,760 absent-key events**). Both producers preserve
the multiset of every 64-bit pattern, including signed zeros, subnormals,
infinities, and four distinct NaN encodings.

For both matching pairs, the Rust consumer independently confirmed all 2,380
runs were nondecreasing and found **6,942/6,942** stored keys. The descriptor
mismatch path rejected both cross-pair corpora before lookup unless explicitly
forced. All 4,760 absent probes remained misses in the matching runs.

### Unchecked cross-order lookup is observably wrong

| Producer order | Consumer order | Runs nondecreasing under consumer | Stored hits | Stored misses |
|---|---|---:|---:|---:|
| `GoCmp` | `IeeeTotal` | 1,425 / 2,380 | 5,640 / 6,942 | 1,302 |
| `IeeeTotal` | `GoCmp` | 1,534 / 2,380 | 5,544 / 6,942 | 1,398 |

Across both cross-order directions, unchecked search missed **2,700 of 13,884**
stored-key lookups. It produced zero absent-key false positives on this fixed
probe set. The result is intentionally narrower than the proposal's reported
counts because the exact 13 encodings, search implementation, and duplicate-key
handling differ; it still falsifies the assumption that preserving per-value
bits also preserves the relation needed by a multi-value lookup.

### Adjacent-check handoff

The audit mode ignored the mismatched descriptor, checked adjacent keys once
under the target order, and processed only runs that passed:

- `GoCmp` corpus read as `IeeeTotal`: **1,425 accepted / 955 rejected**; all
  **4,120** stored-key lookups in accepted runs hit.
- `IeeeTotal` corpus read as `GoCmp`: **1,534 accepted / 846 rejected**; all
  **4,440** stored-key lookups in accepted runs hit.

This demonstrates the safe fallback in this model: either trust a matching
descriptor or pay for one adjacent-key pass; never silently search under an
unknown/mismatched relation.

### Compile-time generated pairing

`GenerateRustLookupBinding(OrderGoCmp)` emits the typed GoCmp lookup binding.
The positive Rust program compiled, executed, and searched a `Sorted<GoCmp>`
view. The negative generated program targeting `Sorted<IeeeTotal>` failed to
compile with a concrete Rust type mismatch. This supplies a static gate for the
cross-language side where both orders are known to generated code; the runtime
descriptor remains necessary at the dynamic boundary.

### Robustness and verification commands

Run from this spike directory:

```sh
go test ./... -v
go test -race ./...
go vet ./...
go test -cover ./...
cargo fmt --check --manifest-path rust-consumer/Cargo.toml
cargo clippy --manifest-path rust-consumer/Cargo.toml -- -D warnings
./check.sh
go test -run '^$' -fuzz FuzzReadCorpusNeverPanics -fuzztime=5s
```

Observed environment: Go 1.27.4 and Rust 1.100.0 linux/amd64. The repository
pins Go 1.26.9 and Rust 1.99.0; those exact binaries were not installed here.

- complete Go suite: pass;
- race detector: pass in 1.621 s;
- `go vet`: pass;
- Go package statement coverage: **74.6%** (the thin producer command adds no
  tested statements);
- `cargo fmt --check` and `cargo clippy -D warnings`: pass;
- executable `check.sh`: matching and audited cross-order paths pass;
- corpus-parser fuzzer: **187,476 executions in 5 seconds**, no panic/crash.

No Hybrid compiler/runtime behavior changed, so no compiler-suite result is
claimed.

## Verdict

**M1 feasibility: pass for the two named binary64 orders.**

Per-value bit preservation is insufficient evidence that another language can
search the slice: both unchecked cross-order directions produced substantial
stored-key misses. A descriptor plus one adjacent-key invariant pass safely
accepted every run that actually respected the consumer order, while a
generated Rust type bound rejected the statically known incompatible pair at
compile time.

This is worth carrying into a binding design, but only as an order-aware
borrowed view rather than a free bitcast. Raw slices should remain raw.

## Limitations

- This prototype crosses processes through a binary corpus. It proves descriptor
  and lookup semantics, not a live zero-copy Go-to-Rust pointer handoff. Within
  the Rust consumer, one `Vec<f64>` per run is reused for every lookup without a
  re-sort or per-lookup copy; a real FFI still needs ownership, pinning, and
  mutation-lifetime rules.
- Only `GoCmp` and `IeeeTotal` are modeled. User-defined, locale-sensitive, or
  payload-specific comparators need their own compatibility rules.
- The corpus is a finite adversarial fixture, not a proof over all binary64
  values or all search algorithms.
- The lookup binding is generated for the statically known GoCmp side. The
  dynamic descriptor still protects an independently compiled consumer.
- An ordinary runtime wrapper may provide the descriptor check and adjacent
  scan with the same cost; this spike does not claim unique compiler-only value.

AI assistance: implementation, tests, measurements, and this write-up were
prepared with Codex for the submitting GitHub account.
