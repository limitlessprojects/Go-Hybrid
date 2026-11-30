# Pre-registration: W-4951 heap-freedom certificate (frozen before running)

Issue: [#4951](https://github.com/limitlessprojects/Go-Hybrid/issues/4951)
(Wildcard Track) - "Certify heap freedom on linked Go artifacts".

This file was written and committed before the verifier was run on the
corpus. The corpus, the rule set, the predictions and the rejection
criteria below are frozen. RESULTS.md reports what actually happened,
including every place reality disagreed with this file.

## Why this spike exists

The proposer's preliminary calibration (issue comment, 2026-11-30) ran
on macOS arm64 with Go 1.27.3, measured allocation counts, and showed
objdump excerpts. It built no verifier and did not use the toolchain
this repo pins. This spike builds the verifier, on the pinned
toolchain, and re-derives the corpus independently: the kernel shapes
below are written from the issue text (fixed-buffer kernels; append
past capacity; dynamic formatting; an indirect call; unresolved stack
growth), not copied from the calibration gist.

## Pinned build (the certificate is only about this exact build)

- Toolchain: Go 1.26.9 (the repo pin: CONTRIBUTING.md, tools/env.sh,
  release-matrix.yml), `go version` must print
  `go version go1.26.9 linux/amd64` or the run aborts.
- Target: linux/amd64, one target only.
- Flags: `CGO_ENABLED=0 GOTOOLCHAIN=local GOPROXY=off`,
  `go build -trimpath -buildvcs=false`.
- Step zero: build the corpus twice; the two binaries must be
  byte-identical (SHA-256 recorded in RESULTS.md). If they are not,
  nothing else in this spike means anything.

## Corpus (corpus/, package main, every entry point //go:noinline)

Positive controls - fixed-size values and caller-owned buffers only;
each must CERTIFY and must measure 0 allocs/run:

- P1 `main.FillFixed` - fill a caller-owned [32]byte, return last byte.
- P2 `main.ChecksumFixed` - FNV-1a over a caller-owned [256]byte.
- P3 `main.MixColumns` - 8 mixing rounds over a caller-owned [16]uint32.
- P4 `main.MatVec4` - fixed 4x4 int64 matrix times vector, caller-owned.
- P5 `main.CopyFixed` - copy between two caller-owned [64]byte arrays.

Negative controls - each must NOT certify, for the stated edge-level
reason (a bare "it allocated when measured" is not an acceptable
witness):

- N1 `main.AppendOne` - append with no capacity precondition.
  Expected witness: a call path reaching the allocator through
  `runtime.growslice`. (Measurement cross-check: 0 allocs/run with
  spare capacity, at least 1 with a full slice - the warm-sample trap:
  the spare-capacity reading must not rescue the certificate.)
- N2 `main.FormatValue` - `fmt.Sprintf` dynamic formatting.
  Expected witness: a call path to the allocator through `fmt.Sprintf`.
- N3a `main.CallIndirect` - call through a func value.
  Expected witness: an unresolved register-indirect CALL in the
  entry's own body. (Measurement is expected to read 0 allocs/run for
  the concrete callback; that must not rescue the certificate.)
- N3b `main.CallIface` - call through an interface value.
  Expected witness: an unresolved indirect CALL, as N3a.
- N4 `main.SumRecursive` - data-dependent recursion over the buffer.
  Expected witness: a cycle in the reachable set (the entry reaches
  itself), i.e. stack growth no target-specific rule in this set can
  bound. (Measurement is expected to read 0 allocs/run.)

## The verifier (verifier.py, Python 3 stdlib only)

1. Parse `go tool nm` for text-symbol addresses and `go tool objdump`
   for instructions; recover, per function, the set of direct call
   edges (CALL or JMP whose operand resolves to another function's
   entry), the set of indirect/unresolved call edges (CALL with a
   register or memory operand), and any JMP whose target resolves
   neither inside the function nor to a function entry.
2. Allocator seeds: every symbol matching `runtime.mallocgc*`. A
   function is allocating if it reaches a seed through direct edges
   without crossing a trusted symbol (trusted symbols are graph cuts).
3. Trusted symbols (the only exemptions; each is recorded on any
   certificate that uses it):
   - `runtime.morestack.abi0`, `runtime.morestack_noctxt.abi0` -
     stack growth only. This is a non-leaf exemption, justified by
     the acyclicity rule below: with an acyclic reachable set, total
     stack growth is bounded by the sum of frame sizes over the
     longest call path. Stack memory is not Go heap objects; the
     certificate claims nothing about stack usage beyond boundedness.
   - Leaf memory helpers (`runtime.memmove`, `runtime.memclr*`,
     `runtime.typedmemmove`, `runtime.typedmemclr`,
     `runtime.duffzero`, `runtime.duffcopy`, and any other symbol
     explicitly added to the trusted list in verifier.py): trusted
     only if the recovered graph proves each is a leaf (no direct
     edges, no indirect edges). The verifier checks this mechanically
     and fails the whole run if a trusted leaf is not a leaf.
4. Certification of an entry point E - REJECT with a printed witness
   if any of these holds over the reachable set from E (trusted
   symbols cut the traversal):
   - a reached function contains an indirect or unresolved call edge;
   - a reached function has a direct edge to a symbol with no
     recovered body (unknown symbol);
   - a reached function is allocating (witness: shortest path from E
     to a `runtime.mallocgc*` seed);
   - the reached set contains a cycle (witness: the cycle), which
     makes stack growth unbounded and voids the morestack rule;
   - a reached function is neither a corpus function (`main.*`), nor
     E itself, nor a trusted symbol (unreviewed symbol - witness:
     the symbol name).
   Otherwise CERTIFY, printing the build digest, the reached set and
   the trusted symbols used.

## Cross-checks (independent of the verifier's verdicts)

- (a) Allocation measurement: the corpus binary itself prints
  `testing.AllocsPerRun` counts after initialization for every case
  (AppendOne in both capacity variants). Agreement required: every
  CERTIFIED case measures exactly 0. Disagreement rejects the rule
  set (criterion A below). Measurement is never used to certify.
- (b) Independent edge inspection: crosscheck.py re-derives direct
  call targets from the raw .text bytes (0xE8 rel32 scan over the
  ranges `go tool nm` reports), without using the objdump parse.
  Every direct edge the verifier used must appear in the raw scan's
  candidate set (superset property); violations are reported, not
  silently absorbed. The full disassembly of every reached function
  of every corpus entry is small enough to eyeball, and RESULTS.md
  records that inspection.

## Rejection criteria for the whole approach (from the issue)

- Criterion A: if any certified case allocates (cross-check (a)
  disagrees), the rule set is rejected.
- Criterion B: if the positive corpus cannot be certified without
  broad exemptions for Go runtime symbols, the approach is rejected.
  The complete list of trusted symbols actually used by the five
  positive certificates is printed in RESULTS.md and judged there,
  in the open: the pre-registered expectation is the morestack pair
  plus at most the leaf memory helpers named above.

## Predictions (recorded before running)

- P1-P5 certify; N1-N4 (N3 counting as two cases) are rejected with
  the witnesses named above.
- Measurements: P1-P5 = 0; N1 room = 0, N1 full >= 1; N2 >= 1;
  N3a = 0; N3b = 0; N4 = 0. Three of the six negative cases are
  therefore expected to measure allocation-free while still being
  refused - that gap between measurement and certificate is the
  point of the issue.
