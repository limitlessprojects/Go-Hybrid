# W-5002 heap-free pipeline spike

Toolchain: go1.22.2 linux/amd64 (the issue comment reports 1.27.4; repo pins 1.26.9).
Run: `go vet ./... && go test -count=1 -race .`

| Claim in issue #5002 | Result |
|---|---|
| Linear pipeline, slot reuse (b3 reuses b1) | scratch 8192 B, matches reference, 256/256 seeds |
| Fan-out/fan-in, both branches live | L=0 R=4096 T=0, 8192 B, 256/256 seeds |
| Bounded loop reusing slots | 8192 B, 256/256 seeds |
| Loop-carried buffer cannot share | 9216 B (8192 + 1024), 256/256 seeds |
| 0 allocs/call (AllocsPerRun, 100 runs) | 0 for all four; caller `[8192]byte` stays on stack |
| Bad layout (0,0,0) invisible to alloc counting | 0 allocs yet 256/256 outputs disagree; Check rejects with ErrOverlap |
| Mutated overlapping certificate rejected | every time-overlapping pair, all 4 fixtures |
| Returned subslice of scratch rejected | ErrEscape |
| Early release rejected | Verify re-derives lifetimes, ErrEarlyRelease |
| Unknown / allocating callee rejected | ErrAlloc; known zero-alloc callee accepted |
| Bounds, alignment, read-before-write | ErrBounds, ErrAlign, ErrReadBeforeWrite |

Mutation proofs: disabling the overlap test in `Check` fails the negative tests;
disabling it in `Place` fails every fixture.

Scope: the checker validates a step IR, not Hybrid or Go source. Extracting
lifetimes from `.hy`, and checking compiler-generated layouts, remain open.
