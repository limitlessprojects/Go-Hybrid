# PREREGISTRATION - W-4966 bounded-round recognizer interrogation policies

Frozen before any run, 2026-11-30. This file is committed before the
implementation produces any number. If a gate below fails, the failure is
published in RESULTS.md as measured; the gates are not edited afterwards.

## Question

Issue #4966 proposes compiling recognizer revisions into a bounded-round
interrogation policy (adaptive batches of Boolean recognizer calls) instead
of the static probe pack of #4807 / PR #4877. Its falsification milestone:
consume the finite answer-vector output of #4877, build a standalone policy
artifact, replay every modeled candidate against it, compare against exact
fixed packs and serial policies under the same latency model, and publish
wins and losses.

## Frozen model

- Input: candidates C, tests T, Boolean matrix M[c][t].
- Candidates with identical rows are one class. Identification = naming the class.
- Policy: rooted tree; each internal node asks a batch of 1..k tests in one
  round; edges are realized answer vectors; leaves name classes.
- Path cost Q + L*R (Q = tests on path, R = rounds on path). Objective:
  worst case over candidates.
- Fixed pack: one round, unlimited width, minimum separating test set.
- Serial policy: width 1.
- Bounded-round policy under test: width k <= 3 (the issue's experimental
  width), best over R = 1..Rmax. The pack is OUTSIDE this width cap, so the
  policy can genuinely lose to it; losses are published, not hidden.

## Frozen budgets

- DP state cap: 200,000 states. Pack-solver node cap: 200,000 nodes.
- Exceeding a cap degrades the result to `upper_bound` (greedy tree,
  replay-verified) or `inconclusive`. A capped run NEVER reports `optimal`.

## Frozen fixtures

1. laminar16: candidates 0..15; 15 tests = left-half membership of each
   non-leaf node of the complete binary interval tree over [0,16).
2. grammars8: #4877's published eight-grammar matrix; candidates
   grammar-000..111; tests = probes "+0", "0", "_"; row = the candidate's
   3-bit answer code.
3. tags6: #4877's published tag matrix; tag-a..tag-d one-hot over 4 tag
   probes; tag-base and tag-base-extra-state all-zero (one class).
4. Random sweep fixtures: generated in-process, seeds 4966000..4966059,
   4-10 candidates, 3-8 tests, entries uniform random bits, duplicate rows
   collapsed into classes (fixtures with <2 classes discarded and replaced
   by the next seed).

## Frozen gates

- G1 (witness exactness, laminar16): pack size = 15; serial worst-case
  Q = 4; best width-3 policy with R <= 2 has worst-case Q = 6 and R = 2;
  at L = 4: serial cost 20, pack cost 19, policy cost 14; no width-3
  policy with R <= 4 beats 14 at L = 4; the R = 3 optimum costs 5 + 3L.
- G2 (replay soundness): every fixture, every candidate replays through
  the emitted JSON artifact to its own class; replay-measured worst-case
  cost equals the compiler's claimed cost for L in {0,1,2,4,8,16}.
- G3 (cross-implementation): exact DP cost == independent brute-force
  cost on every fixture with <= 8 classes and <= 6 tests, including 20
  seeded random fixtures in that range.
- G4 (laminar bound): for interval-tree families over 4, 8, 16, 32
  candidates, any policy with <= q calls per path, <= r rounds, width
  <= k separates at most (a+1)^(r-b) * (a+2)^b classes, where
  q' = min(q, r*k), a = floor(q'/r), b = q' mod r. Attainment check:
  (16 classes, r=2, k=3, q=6) gives bound exactly 16.
- G5 (budget honesty): laminar16 compiled under a 10-state budget returns
  status upper_bound or inconclusive (never optimal), and any artifact it
  returns still replay-verifies.
- G6 (published sweep): over the 60 seeded random fixtures and
  L in {0,1,2,4,8} (300 comparisons), count strict wins / ties / losses of
  the width-3 bounded-round policy against BOTH baselines (a strict win
  beats serial AND pack; a loss is worse than either). Counts are
  published as measured with no pass threshold; every fixture where the
  policy loses to the pack at L = 4 is named.

## Frozen verdict criteria (from the issue)

Report against all three rejection criteria in the issue:
(1) Do ordinary (random) revision histories rarely benefit? -> G6 counts.
(2) Is the extra proof surface justified? -> artifact + replay surface size.
(3) Is real latency represented by the model? -> explicitly NOT measured
    here; stays open, stated as such.
