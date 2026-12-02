# Spike: Fixed-Rate Channel Cycle Lowering (#4997)

## Hypothesis & Verification
This spike implements and verifies the Synchronous Dataflow (SDF) lowering proposed in #4997 for cyclic, fixed-rate actor networks (`A` consumes 2 feedback, produces 2 data; `B` consumes 3 data, produces 3 feedback).

1. **Schedule Enumeration:** Confirmed that with initial state `(4, 0)` and capacities `(4, 4)`, `AABAB` is the **unique** valid 5-step periodic schedule:
   `(4,0) -> (2,2) -> (0,4) -> (3,1) -> (1,3) -> (4,0)`.
   With `(3, 0)` initial tokens, 0 schedules pass prefix availability checks despite balanced rate equations.
2. **100-Period Differential Check:** Verified that lowering `A` (two-sample swap) and `B` (three-sample rotate) into a single sequential loop over bounded FIFO rings produces a byte-exact token trace identical to a concurrent Go `chan` reference over 100 periods.
3. **Capacity Falsifier:** Confirmed that reducing either certified edge capacity by 1 token (`4 -> 3`) is deterministically rejected by the certificate prefix verifier.

## Relation to W-018 & Cost Honesty
- **Relation to W-018 (#378):** Extends the acyclic/task-network SDF certificate model specifically to cyclic feedback loops where no topological sort exists, proving deadlock-freedom via initial token priming (`4` feedback tokens).
- **Corpus & Trade-offs:** In real `.hy` workloads, pure fixed-rate feedback cycles without `select`, `close`, or data-dependent branching are rare (mostly DSP/ring-pipeline kernels). Furthermore, eliminating goroutines removes channel synchronization overhead (~10x–30x speedup on fine-grained token swaps) at the cost of sacrificing multi-core parallelism when actor bodies are compute-heavy. Therefore, this optimization should remain strictly **opt-in** for fine-grained, closed-cycle kernels.

## How to Run
```bash
cd spikes/w-fixed-rate-cycle-4997
go test -v -race -bench=.
```
