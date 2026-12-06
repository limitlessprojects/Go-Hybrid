# Spike Results: W-4951 (Issue #4951)

## Summary

Standalone verification spike for the Wildcard Track proposal
"Certify heap freedom on linked Go artifacts". The proposer ran a
preliminary calibration on macOS arm64 with Go 1.27.3: allocation
measurements and objdump excerpts, no verifier, and not the toolchain
this repo pins. This spike builds the verifier on the pinned
toolchain (Go 1.26.9, linux/amd64), re-derives the corpus from the
issue text, and runs the issue's own falsification protocol:
pre-registered corpus, allocation measurement as an independent
cross-check only, and independent inspection of the recovered call
edges. All five fixed-buffer kernels certify; all five negative
shapes are refused, each with an edge-level witness. Neither of the
issue's two rejection criteria fires. No Hybrid language or compiler
change.

## Pre-registered expectations (PREREGISTRATION.md, committed first)

- Two builds of the corpus are byte-identical; the certificate names
  that digest.
- P1-P5 (FillFixed, ChecksumFixed, MixColumns, MatVec4, CopyFixed)
  certify and measure 0 allocs/run.
- N1 AppendOne is refused with a path through `runtime.growslice`;
  N2 FormatValue with a path through `fmt.Sprintf`; N3a/N3b
  (func-value and interface calls) with an unresolved indirect CALL;
  N4 SumRecursive with a cycle in its reachable set.
- Measurements: AppendOne 0 with spare capacity and at least 1 full;
  the two indirect cases and the recursion measure 0 - three warm
  samples that must not rescue a certificate.

## Raw results (run 2026-11-30, Python 3 stdlib + pinned Go)

```
toolchain: go version go1.26.9 linux/amd64
build 1 sha256: 5eef7b0ab76a73413a64cd002d3eebb478ca747017e2b28fa1b9d3d840764312
build 2 sha256: 5eef7b0ab76a73413a64cd002d3eebb478ca747017e2b28fa1b9d3d840764312
recovered 2059 function bodies
main.FillFixed:     CERTIFIED (reached 1; trusted: none)
main.ChecksumFixed: CERTIFIED (reached 1; trusted: none)
main.MixColumns:    CERTIFIED (reached 1; trusted: none)
main.MatVec4:       CERTIFIED (reached 1; trusted: none)
main.CopyFixed:     CERTIFIED (reached 1; trusted: runtime.memmove,
                     runtime.morestack_noctxt.abi0)
main.AppendOne:     REJECTED [allocator reachable]
  main.AppendOne -> runtime.growslice -> runtime.mallocgc
main.FormatValue:   REJECTED [allocator reachable]
  main.FormatValue -> fmt.Sprintf -> runtime.slicebytetostring
    -> runtime.mallocgc
main.CallIndirect:  REJECTED [indirect call edge]  CALL CX
main.CallIface:     REJECTED [indirect call edge]  CALL DX
main.SumRecursive:  REJECTED [allocator reachable] (+38 more reasons)
  main.SumRecursive -> runtime.panicBounds -> runtime.panicBounds64
    -> runtime.convTnoptr -> runtime.mallocgc
  and: cycle in reachable set: main.SumRecursive -> main.SumRecursive
```

Measurement cross-check (the corpus binary's own AllocsPerRun,
after initialization; never an input to a verdict):

```
go1.26.9 linux/amd64
FillFixed          0 allocs/run
ChecksumFixed      0 allocs/run
MixColumns         0 allocs/run
MatVec4            0 allocs/run
CopyFixed          0 allocs/run
AppendOne (room)   0 allocs/run
AppendOne (full)   1 allocs/run
FormatValue        1 allocs/run
CallIndirect       0 allocs/run
CallIface          0 allocs/run
SumRecursive       0 allocs/run
```

Independent edge cross-check (crosscheck.py: raw .text byte scan,
no shared code with the verifier's objdump parse): the superset
property holds for all 677 functions the verifier reached across the
ten verdicts - every direct edge the verifier used appears in the
raw scan's candidate set. Manual inspection on top of that: the
bodies of the four self-contained kernels and of `runtime.memmove`
contain no CALL instruction at all, only local jumps; CopyFixed's
only calls are the two trusted symbols on its certificate.

Tests: `python3 -m unittest discover -s tests` - 12 passed, 0 failed.

## The proposer's calibration, re-run on the pinned toolchain

Every qualitative claim in the calibration comment reproduces under
Go 1.26.9 linux/amd64 (the calibration itself used Go 1.27.3 on
darwin/arm64 and said so):

- Two rebuilds byte-identical: holds (digests above).
- Fixed-buffer loop measures 0 allocations: holds (FillFixed).
- Append measures 0 with spare capacity, 1 with a full slice, and
  its linked code calls `runtime.growslice`: holds, exactly.
- The warm indirect call measures 0 while its register-indirect
  CALL stays unresolved in the linked body: holds (`CALL CX`).

What the calibration could not say, and this spike adds: whether a
machine-checked rule set over the recovered graph separates those
cases. It does, on this corpus.

## Where reality disagreed with the pre-registration

Three places, all recorded rather than smoothed over.

1. **The first run rejected the rule set itself.** Two causes. One
   was a bug in this spike's verifier: jump targets were classified
   against a function body that was still being read, so forward
   jumps inside the large assembly bodies (runtime.memmove spans
   0x4820a0-0x48246a) looked "unknown". Fixed by resolving edges in a
   second pass over complete bodies; no rule changed. The other
   cause is a finding, next point.
2. **Three candidate trusted symbols are not leaves.**
   `runtime.memclrHasPointers`, `runtime.typedmemmove` and
   `runtime.typedmemclr` all call `runtime.bulkBarrierPreWrite` -
   the GC write barrier - in the recovered graph. Under the frozen
   rule (trusted only if provably leaf-closed) they are not
   exempted, and they were removed from the trusted list before the
   recorded run. Consequence, stated plainly: a kernel that copies
   or clears pointer-carrying memory through the typed helpers
   cannot certify under this rule set. Of the remaining leaf
   candidates, `runtime.memmove` and `runtime.memclrNoHeapPointers`
   occur in this binary and verify as true leaves (no direct edges,
   no indirect edges, no unknown jumps); `runtime.duffzero` and
   `runtime.duffcopy` do not occur in this binary at all, so this
   run verifies nothing about them - they stay on the candidate
   list, gated by the same mechanical check wherever they appear.
3. **SumRecursive's first witness is not the predicted one.** The
   recursion is refused on two independent grounds. The predicted
   cycle is there (`main.SumRecursive -> main.SumRecursive`). But
   the shortest witness is stronger: the index `buf[i]` cannot be
   proven in range by the compiler, so the body carries a
   bounds-check panic path, and panic machinery allocates
   (`runtime.panicBounds -> runtime.panicBounds64 ->
   runtime.convTnoptr -> runtime.mallocgc`). A certificate with no
   input precondition cannot exclude that path, so it counts. The
   verifier now reports every reason that applies instead of the
   first one; the extra reason counts on the other negatives
   (+37, +65) are the same effect downstream of an allocator
   reach - once a closure reaches the runtime, it reaches indirect
   edges and unreviewed symbols in bulk. The verdicts do not depend
   on those extra reasons.

## Scoring the issue's two rejection criteria

- **Criterion A - a certified case allocates: NOT triggered.**
  All five certified kernels measure exactly 0 allocs/run, and the
  independent byte-scan cross-check found no edge the verifier
  missed in any reached function.
- **Criterion B - certification needs broad runtime exemptions:
  NOT triggered, and the exemption list shrank during the run.**
  Across all five positive certificates, exactly two trusted
  symbols are used: `runtime.morestack_noctxt.abi0` and
  `runtime.memmove`, both by CopyFixed alone. The other four
  certificates use no exemptions at all. Three further candidate
  helpers were disqualified by evidence (point 2 above) rather than
  waved through.

## Limits, stated on the certificate's behalf

- One target only: Go 1.26.9, linux/amd64, the recorded flag set.
  Any other toolchain, platform or flag set voids these
  certificates; that is the proposal's own design, not a caveat
  added here.
- The morestack exemption rests on the acyclicity rule: stack
  growth is bounded because the reachable set cannot recurse.
  Certificates say nothing else about stack usage.
- Panic paths count as allocator-reachable. A kernel whose body
  keeps a bounds check, a nil check or a type assertion with a
  live panic branch will be refused even if the panic is
  unreachable for the inputs the author intends; removing the
  check from the emitted code (or accepting the refusal) is the
  only way through. This is a deliberate, conservative reading of
  "can reach an allocator".
- Measurement remains a cross-check, not evidence: three of the
  five refused shapes measure 0 allocs/run.

## Verdict

The approach survives its own falsification protocol on the
pre-registered corpus and the pinned toolchain: a small useful
kernel corpus certifies with a two-symbol exemption surface, every
refusal carries an edge-level witness, and the measurement trap the
proposal warned about (warm zeros for append-with-room, the
indirect call and the recursion) is refused in all three forms.
