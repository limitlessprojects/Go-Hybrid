# W-4951 spike: certify heap freedom on a linked Go artifact

Issue: [#4951](https://github.com/limitlessprojects/Go-Hybrid/issues/4951)
(Wildcard Track) - "Certify heap freedom on linked Go artifacts".

## The contract

Hybrid's guarantees are decided in the source checker, but whether a
shipped entry point allocates is decided later, by the Go compiler's
inlining and escape choices on the linked binary. This spike builds
the artifact-level verifier the issue proposes: pin one build, record
its digest, recover the closed set of machine-code functions reachable
from one entry point, and issue a certificate only if no edge is
unresolved and nothing reached can allocate. Source-level diagnostics
have no authority here; the binary is the unit of the guarantee.

## What this spike does

Standalone directory (no Hybrid language or compiler change):

- `PREREGISTRATION.md` - the frozen protocol: pinned build, corpus,
  rule set, cross-checks, rejection criteria and per-case predictions,
  committed before any run.
- `corpus/` - a small Go program written from the issue text: five
  fixed-buffer kernels that must certify, and the four shapes that
  must not (append past capacity, dynamic formatting, indirect calls,
  data-dependent recursion). Its `main` is a measurement harness
  (`testing.AllocsPerRun`) used only as an independent cross-check.
- `verifier.py` - the verifier. Builds the corpus twice with the
  pinned toolchain (Go 1.26.9, linux/amd64, `-trimpath
  -buildvcs=false`, CGO off), requires byte-identical rebuilds,
  recovers the call graph from `go tool nm` + `go tool objdump`, and
  certifies or rejects each entry in `entries.txt` with a witness.
- `crosscheck.py` - an independent edge check that shares no code
  with the verifier's parse: it scans the raw .text bytes for 0xE8
  call opcodes and requires every edge the verifier used to appear
  in the raw candidate set.
- `RESULTS.md` - what actually happened, scored against the issue's
  two rejection criteria.

## The rule set in one paragraph

Allocator seeds are the `runtime.mallocgc*` symbols; a function is
allocating if it reaches a seed without crossing a trusted symbol.
Trusted symbols are the only exemptions, and they are cuts in the
graph: the morestack pair (stack growth only, kept honest by the
acyclicity rule) plus leaf memory helpers that the verifier proves,
mechanically, to be closed inside the trusted set with no indirect
edges. A certificate is refused - with the offending edge, path,
cycle or symbol printed - if any reached function has an indirect or
unresolved call, calls a symbol with no recovered body, reaches an
allocator, forms a cycle, or is a non-corpus symbol nobody reviewed.
Measurement never certifies; it can only falsify.

## Run

```bash
python3 verifier.py                             # build, verify, verdicts
python3 crosscheck.py                           # independent edge check
python3 -m unittest discover -s tests -v        # 12 tests
```

Python 3 standard library only. The Go toolchain must be the pinned
Go 1.26.9 (see tools/env.sh); pass `--go /path/to/go` or set `$GO`.
Build artifacts and verdict JSON land in `build/` (not committed).
