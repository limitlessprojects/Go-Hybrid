# Preregistration: W-4984 Recognizer Probe Certificates Under Single-Fault Answers

## Hypothesis
For a finite revision corpus $C$ with admissible tag sets $T(r)$, a distinct-tag distance-3 probe certificate ($d_H(T(r_i), T(r_j)) \ge 3$ for all distinct classes $r_i \neq r_j$) recovers the exact equivalence class under at most $t = 1$ arbitrary flipped probe answer using fewer total probe calls than triplicating a minimal clean pack ($3 \times |P_{\text{clean}}|$), **provided** the corpus satisfies minimum pairwise separation $\min_{i \neq j} d_H(T(r_i), T(r_j)) \ge 3$.

## Falsification Criteria
1. **Separation Bottleneck:** If two distinct classes in the frozen corpus differ on fewer than 3 tags ($d_H < 3$), no distinct-tag certificate exists even with unlimited search; the witness pair is emitted explicitly.
2. **Call-Count Parity:** If $3 \times |P_{\text{clean}}| \le |P_{\text{cert}}|$ on the frozen corpus, distinct-tag redundancy gives zero call savings over naive triplication.
