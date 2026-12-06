# W-4992 floating-point threshold guard spike

This directory tests the proposal in
[limitlessprojects/Go-Hybrid#4992](https://github.com/limitlessprojects/Go-Hybrid/issues/4992):
reorder a read-only `float64` reduction for parallel execution, but publish the
source-order threshold decision only when a conservative rounding radius proves
that both addition trees agree. Otherwise, replay the source-order loop.

The spike is deliberately standalone. It does not change the Hybrid checker or
emitter, and it makes no claim that Hybrid can already recognize the proposed
fragment.

## Reproduce

```sh
cd spikes/w4992-float-threshold-spike
go test ./...
go test -run '^$' -bench . -benchmem -count=5
```

`PREREGISTRATION.md` was committed before the implementation and records the
positive controls and falsifiers. `RESULTS.md` records the observed outcome.

The result is conditional: far thresholds can justify parallel evaluation on
this host, while a value near the threshold pays for a second source-order pass.

