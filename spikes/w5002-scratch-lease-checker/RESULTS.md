# W-5002 spike results

**Proposal:** [limitlessprojects/Go-Hybrid#5002](https://github.com/limitlessprojects/Go-Hybrid/issues/5002)

This is a standalone certificate checker and runtime fixture, not a compiler
pass. The checker accepts a schedule only when every required lease has exactly
one in-bounds, aligned placement; no two live byte ranges overlap; all admitted
calls have known zero-allocation summaries; and no lease escapes.

## Environment

- Go 1.27.4, linux/amd64
- Intel Core i5-10210U, 8 logical CPUs
- Five benchmark samples after an uncontended run

## Certificate gates

| Gate | Observed result | Verdict |
|---|---|---|
| Linear slot reuse | Accepted | **PASS** |
| Fan-out/fan-in with post-join reuse | Accepted | **PASS** |
| Bounded loop with cross-iteration reuse | Accepted | **PASS** |
| Live overlap mutation | Rejected as `W5002_LIVE_OVERLAP` | **PASS** |
| Misalignment mutation | Rejected as `W5002_MISALIGNED` | **PASS** |
| Out-of-bounds mutation | Rejected as `W5002_OUT_OF_BOUNDS` | **PASS** |
| Missing placement | Rejected as `W5002_MISSING_PLACEMENT` | **PASS** |
| Lifetime/shape mismatch | Rejected as `W5002_SHAPE_MISMATCH` | **PASS** |
| Escaped lease | Rejected as `W5002_ESCAPED_LEASE` | **PASS** |
| Unknown call effect | Rejected as `W5002_UNKNOWN_EFFECT` | **PASS** |
| Nonzero allocation summary | Rejected as `W5002_NONZERO_ALLOCATION` | **PASS** |

## Independent overlap oracle

The byte-at-a-time oracle agrees with the checker on 100,000 deterministic small
layouts. A 20-second coverage-guided fuzz run completed 822,863 executions with
no overlap-decision mismatch. Sizes, offsets, and lifetimes are normalized into
the oracle's bounded domain before comparison, so the diagnostic and the oracle
still remain different implementations.

## Motivating runtime fixture

The fixture uses two 4,096-byte branch buffers that are live together and a
third target buffer that reuses the left branch after the join.

- Valid placement matched an independent three-array reference on all 256 byte
  seeds.
- Forcing both branch leases to offset zero disagreed with the reference on all
  256 seeds, so allocation counting would miss a live-alias bug.
- `testing.AllocsPerRun` reported **0 B/op and 0 allocs/op** for the valid kernel
  after scratch setup.
- Median benchmark time was **23,430 ns/op** for the complete fixture.

## Interpretation

The result supports a narrow implementation plan:

1. compile or derive leases and their half-open lifetimes;
2. check a proposed placement independently of the optimizer;
3. fail closed on unknown effects and escapes; and
4. emit only from a checked plan.

The hard part remains outside this spike: extracting the schedule and call
effects from real Hybrid code. Zero allocations for this fixture also does not
prove that every caller keeps its scratch storage off the heap.

## Reproduction

```sh
cd spikes/w5002-scratch-lease-checker
go test ./...
go test -race ./...
go vet ./...
go test -run '^$' -fuzz FuzzCertify -fuzztime=20s
go test -run '^$' -bench . -benchmem -benchtime=500ms -count=5
```

AI assistance is disclosed. The work is limited to the certificate checker and
fixtures described above.

