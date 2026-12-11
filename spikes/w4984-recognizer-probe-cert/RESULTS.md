# Results: W-4984 Recognizer Probe Certificates Under Single-Fault Answers

## Empirical Findings on Frozen `hy-syntax/src/lexer.rs` Corpus
Running `python3 spikes/w4984-recognizer-probe-cert/probe_cert.py` against the frozen revision history (`6` distinct equivalence classes across `48` identifier tags) yields a decisive **falsification result** for distinct-tag distance-3 certificates:

| Metric | Value | Notes |
| :--- | :--- | :--- |
| Distinct Revision Classes | `6` | Extracted from `compiler/crates/hy-syntax/src/lexer.rs` |
| Minimal Clean Pack Size ($d_H \ge 1$) | `5` | Separates all 6 classes under fault-free probes |
| Triplicated Clean-Pack Calls ($3 \times |P_{\text{clean}}|$) | `15` | Baseline 1-fault-tolerant repetition strategy |
| Distinct-Tag Distance-3 Certificate | `None (Infeasible)` | Refuted by adjacent pairs with $d_H < 3$ |

### Explicit Refuting Witness Pairs ($d_H < 3$)
- `C4_415e5c61` vs `C5_ea861894`: full Hamming distance `1`
- `C4_415e5c61` vs `C6_ec279edd`: full Hamming distance `1`
- `C2_aa1ff370` vs `C3_ce97c9ea`: full Hamming distance `2`
- `C5_ea861894` vs `C6_ec279edd`: full Hamming distance `2`

## Conclusion & Recommendation
Because adjacent commits in real lexer history differ by a single identifier (`d_H = 1`), no distinct-tag probe pack can achieve $d_H \ge 3$ even with unlimited search. Repeated execution (triplicating the 5-probe clean pack = 15 calls) outperforms distinct-tag redundancy here.

## Reproduction
```bash
python3 spikes/w4984-recognizer-probe-cert/probe_cert.py
```
