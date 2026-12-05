# W-5002 scratch-lease checker spike

This directory tests the proposal in
[limitlessprojects/Go-Hybrid#5002](https://github.com/limitlessprojects/Go-Hybrid/issues/5002):
admit a bounded pipeline only when every temporary buffer has a lease in one
caller-owned scratch region, non-overlapping live leases occupy disjoint bytes,
allocation effects are known and zero, and no accepted lease escapes.

The spike is standalone. It does not extract lifetimes from Hybrid or claim
that the current compiler emits this target.

## Reproduce

```sh
cd spikes/w5002-scratch-lease-checker
go test ./...
go test -race ./...
go vet ./...
go test -run '^$' -bench . -benchmem -count=5
```

`PREREGISTRATION.md` was committed before implementation. `RESULTS.md` records
the observed outcome and limits.

The result is a fail-closed certificate checker plus the motivating runtime
fixture. It does not claim that Hybrid already extracts the leases.

