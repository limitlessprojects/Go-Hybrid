# W-4992 spike results

**Proposal:** [limitlessprojects/Go-Hybrid#4992](https://github.com/limitlessprojects/Go-Hybrid/issues/4992)

This is a standalone proof-of-concept, not a Hybrid compiler change. The source
order remains the oracle. A parallel candidate is published only when the
pre-registered rounding certificate proves that both candidates must produce the
same strict-comparison result; otherwise the complete source-order loop runs.

## Environment

- Go 1.27.4, linux/amd64
- Intel Core i5-10210U, 8 logical CPUs, default `GOMAXPROCS=8`
- 1,000,000 finite `float64` inputs for every benchmark
- five benchmark samples per row after an uncontended rerun

## Correctness and mutation controls

| Gate | Observed result | Verdict |
|---|---|---|
| Ordered cancellation triples | 3,500 worker/threshold decisions: 2,920 certified, 580 replayed, 0 wrong decisions | **PASS** |
| Negative control without guard | 16 decisions differed from source order | **FIRED** |
| Deterministic random corpus | 5,000 arrays: 1,288 certified, 3,712 replayed, 0 wrong decisions | **PASS** |
| 20-second coverage-guided fuzz | 847,008 executions, 0 wrong decisions or panics | **PASS** |
| Non-finite controls | NaN/infinity input and threshold always replayed | **PASS** |
| Exact singleton and all-zero controls | Correct Boolean certified with a zero radius | **PASS** |
| Race detector, vet, and unit tests | All passed | **PASS** |

The negative control uses `[2^53, 1, 1, -2^53]`. The source-order fold rounds the
first three values down before the final subtraction and produces zero; the
two-worker tree retains the extra unit and produces one. At `limit=0.5`, an
unguarded parallel result returns `true` while source order returns `false`.
The certificate replays the source loop.

## Timing

Median milliseconds for the complete guarded operation, including worker
startup, maximum tracking, certificate construction, and any replay:

| Threshold | Source order | 2 workers | 4 workers | 8 workers |
|---|---:|---:|---:|---:|
| far negative (`-1000`) | 3.316 | 3.405 | 2.678 | 2.084 |
| one ULP below source | 3.401 | 6.730 | 6.024 | 5.459 |
| one ULP above source | 3.296 | 6.797 | 6.080 | 5.528 |
| far positive (`1000`) | 3.350 | 3.275 | 2.433 | 2.049 |

The parallel path allocated 2.2-2.8 KiB and 20-32 times per call. Allocation was
not the measured bottleneck.

## Interpretation

- On this host and corpus, 4 workers were 1.24-1.38x faster and 8 workers were
  1.59-1.64x faster when the threshold was comfortably outside the uncertainty
  interval.
- Two workers were roughly break-even on far thresholds.
- A near-threshold decision replayed the source loop and was 1.60-2.11x slower.
  That is the intended safety cost, not a hidden fast-path failure.
- The guard survived a mutation-shaped negative control and a broad fuzz run,
  but finite testing cannot prove the floating-point bound for every input.
  The derivation must still receive independent proof review before any
  compiler lowering.

## Reproduction

```sh
cd spikes/w4992-float-threshold-spike
go test ./...
go vet ./...
go test -race ./...
go test -run '^$' -fuzz FuzzGuardedDecision -fuzztime=20s
go test -run '^$' -bench . -benchmem -benchtime=500ms -count=5
```

## Scope and limitations

This spike measures one dataset shape, threshold distribution, CPU, Go version,
and contiguous worker partition. It does not establish throughput for sparse
thresholds, other architectures, another addition tree, or a different launch
mechanism. It also does not show that Hybrid can recognize the source fragment,
construct the certificate, or remove the original loop from a generic build.

