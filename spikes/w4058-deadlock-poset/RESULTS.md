# Spike results: Wildcard #4058 — finite channel-rank model

- [Proposal #4058](https://github.com/limitlessprojects/Go-Hybrid/issues/4058)
- [Target guarantee: Row 16](../../GUARANTEES.md)
- Status: standalone Python model; no compiler integration or approved milestone claimed.

## Correction to the original spike

The original select check examined only explicit edges. With declared ranks a=0, b=1, c=2 and edges a→b→c, it admitted select(a,c), contrary to the proposal's reachability definition. It also defaulted undeclared ranks to zero. The updated model checks transitive reachability in both directions, rejects undeclared wait/select channels, rejects non-increasing dependency edges and rejects invalid or repeated rank declarations.

## Reproduce

From the repository root, run:

```sh
python spikes/w4058-deadlock-poset/poset_checker.py
```

Observed local result on 2026-12-08: **9/9 unittest groups passed**. The exhaustive group compares the result with a separate Floyd–Warshall-style closure calculation for all 64 forward-edge graphs on four distinct ordered vertices and all 16 vertex subsets (1,024 graph/subset cases). Additional tests cover equal and descending waits, independent branches, direct and transitive dependencies, unknown channels and invalid edges/declarations.

The tested Python file's SHA-256 is `65e64486f74791707190fa19fcc25882cd22de6e619e68e6c8543031e82e80af` (Git blob `f7c920ce8c16105984e56c6aff10989255154590`).

## Limits and falsification

Strict rank increase excludes a directed cycle **in the modeled dependency graph**, since a cycle would require a rank to be strictly less than itself. The model assumes the supplied graph and ranks completely describe relevant waits; it neither extracts them from Hybrid programs nor proves that assumption. An acyclic graph does not rule out a single unmatched send/receive, starvation, external blocking, or missing producers. Buffer capacity/tokens, Go lowering, real runtime allocations, and the proposed 50-topology compiler benchmark remain untested. This is not a proof of general deadlock freedom, zero runtime cost, or M1/M2 completion.

AI-assisted implementation and testing are disclosed. Maintainer review and any award remain separate from these model-level tests.
