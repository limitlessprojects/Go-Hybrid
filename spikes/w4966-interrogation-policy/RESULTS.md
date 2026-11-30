# RESULTS - W-4966 bounded-round recognizer interrogation policies

Spike for #4966 (Wildcard Track). Standalone artifact, Python 3 stdlib
only, no Hybrid language or compiler change. Design and gates were
frozen in `PREREGISTRATION.md` (committed before the first run).

## What was built

- `policy.py` - loads a candidate x test Boolean answer matrix (the
  finite answer-vector output shape of #4877), computes equivalence
  classes, compiles the exact optimal bounded-round policy by minimax
  DP over class subsets (batch width <= 3, budget-capped), solves the
  exact fixed pack by BFS over the partition lattice, derives the
  serial policy as the width-1 case, emits the policy as a JSON
  artifact, and replays **every** candidate through the emitted
  artifact to verify leaf class and measured worst-case cost.
- `crosscheck.py` - independent brute-force search (no memoization, no
  shared code) for small fixtures.
- `sweep.py` - the G6 random-fixture sweep; raw rows in
  `sweep-results.json`.
- Fixtures: the issue's laminar-16 witness (built from the issue text),
  and #4877's two published answer matrices (`grammars8`, `tags6`)
  rebuilt from its RESULTS.md - data only, no code shared with #4877.
- `artifact-laminar16.json` - the compiled witness policy artifact
  (report + tree) at reference L=4, replay-verified.

## Headline result

The proposal's mechanism is **real but narrow**. On the issue's own
structured witness the bounded-round policy strictly beats both
baselines in a middle band of round-launch costs, and the compiler
independently rediscovers the issue's hand-built first round. On
ordinary random revision histories it essentially never strictly wins:
**0 strict wins in 300 seeded comparisons**, against the proposer's
5/195 on their synthetic fixtures. Where the fixed pack is small, the
policy loses to it outright. Details below; the verdict against the
issue's three rejection criteria is at the end.

## G1 - the worked witness reproduces exactly

laminar16 (16 candidates, 15 laminar tests), all values exact/optimal:

| L | serial | fixed pack | bounded-round policy (width <= 3) |
|---|--------|-----------|-----------------------------------|
| 0  | 4      | 15        | 4 (ties serial)                   |
| 1  | 8      | 16        | 8 (ties serial)                   |
| 2  | 12     | 17        | **10 (strict win)**               |
| 4  | 20     | 19        | **14 (strict win)**               |
| 8  | 36     | 23        | **22 (strict win, by 1)**         |
| 16 | 68     | 31        | 38 (**loses to the pack**)        |

- Pack size = 15 (all tests; BFS-proven minimum). Serial worst case =
  4 calls. Best 2-round width-3 policy = 3+3 calls. At L=4 the costs
  are 20 / 19 / **14**, and 14 is the global optimum over R <= 4 -
  every number in the issue's witness reproduced.
- The optimal L=4 policy's first batch is tests {in[0,8), in[0,4),
  in[8,12)} - exactly the first round the issue constructs by hand.
- Minimum worst-case Q with at most 3 rounds is 5 (at L=0 the r<=3
  optimum is 5), matching "three rounds need at least five calls".
- **Correction to our own preregistration:** G1's shorthand "the R=3
  optimum costs 5 + 3L" is wrong as a cost statement. 5 is the minimum
  worst-case *call count* at R<=3; at L=4 the cost optimum over R<=3
  is still 14, because the 2-round policy remains available and a
  third round is never forced. The gate test was corrected to assert
  the issue's actual claim (min Q = 5); the preregistration file is
  unchanged, per its own freeze rule.
- The win band is bounded on both sides: at L=0/1 adaptivity buys
  nothing over serial; at L=16 round overhead makes the policy lose
  to simply asking everything at once.

## G2 - replay soundness

On all three named fixtures, every candidate replays through the
emitted JSON artifact to its own class, and replay-measured worst-case
cost equals the compiler's claimed cost at every L in {0,1,2,4,8,16}.
PASS.

## G3 - cross-implementation agreement

The DP and the independent brute-force search agree on every fixture
small enough for both: grammars8 (policy costs 3/4/5/7/11/19 across
the L grid; pack 3), tags6 (4/6/8/12/20/36; pack 4), and 20 seeded
random fixtures with <= 8 classes and <= 6 tests. PASS.

## G4 - the laminar state bound holds

For interval-tree families over 4, 8, 16 candidates, every optimal
policy the DP found satisfies: classes <= (a+1)^(r-b) * (a+2)^b with
q' = min(q, rk), a = floor(q'/r), b = q' mod r, using that policy's
measured worst-case q. Spot values from the issue check out
(bound(16 classes, q=5, r=2) = 12 < 16; bound(q=6, r=2) = 16, attained;
bound(q=4, r=3) < 16 <= bound(q=5, r=3)). At 32 candidates the bound is
attained by the serial policy (worst Q=5, bound 2^5 = 32). PASS, with
the n=32 caveat under Honest limits.

## G5 - budget honesty

laminar16 compiled under a 10-state budget returns `upper_bound` with
a greedy artifact that still replay-verifies; it never claims
`optimal`. In the full sweep, all 300 policy results were `optimal`
(no budget degradation was needed at those sizes). PASS.

## G6 - random-history sweep: wins and losses, as measured

60 seeded random fixtures (4-10 candidates, 3-8 tests), L in
{0,1,2,4,8}, 300 comparisons, width-3 policy vs both baselines:

| outcome (vs both baselines) | count |
|---|---|
| strict win (beats serial AND pack) | **0** |
| tie (equals the better baseline)   | 227 |
| loss (worse than either baseline)  | 73  |

Split by baseline: vs serial - 233 wins / 67 ties / 0 losses (the
width-3 search space contains width-1 batches, so it can only help
against serial). Vs the fixed pack - 14 wins / 213 ties / **73
losses**. All 14 pack-wins are ties against serial (at L=0 the policy
matches serial's call count while the pack pays for tests it does not
need), which is why the strict-win count is 0.

Named fixtures tell the same story:

- **grammars8** (#4877's grammars): pack = 3 = policy at every L;
  the policy ties the pack and beats serial for L >= 1. Adaptivity
  buys nothing - three probes already carry 3 bits in one round.
- **tags6** (#4877's tags): pack = 4; the width-3 policy **loses to
  the pack at every L >= 1** (L=4: policy 12 vs pack 8), because the
  pack needs 4 tests in one round while any width-3 policy needs a
  second round. It still beats serial (20 at L=4).
- At L=4, 21 of the 60 sweep fixtures lose to the pack (seeds
  4966003, 4966004, 4966010, 4966011, 4966017, 4966022, 4966023,
  4966026, 4966028, 4966031, 4966032, 4966034, 4966036, 4966037,
  4966040, 4966046, 4966047, 4966049, 4966054, 4966055, 4966057;
  full rows in `sweep-results.json`). The pattern is consistent: when
  the minimum pack is <= 4 tests, a second round's launch cost (2L
  total) exceeds the cost of just asking the whole pack at once.

The proposer's own experiments found strict wins in 5/195 comparisons
on their fixtures; on uniform-random matrices we find 0/300. The
difference is plausibly the fixture distribution (their fixtures may
carry more laminar-like structure), not a contradiction: both agree
strict wins are rare, and the witness shows where they live -
structured, laminar-ish test families with large minimum packs.

## Verdict against the issue's rejection criteria

1. **"Ordinary revision histories rarely benefit"** - SUPPORTED by
   this spike's evidence. On random histories the bounded-round
   policy never strictly beat both baselines in 300 comparisons and
   lost to the static pack in 73. The benefit is concentrated in
   structured families with large packs (the witness: 14 vs 19 at
   L=4, a 26% saving) and in a middle band of L.
2. **"The extra proof surface is unjustified"** - MIXED. The artifact
   surface is small (one JSON tree + a replay verifier; the replay
   is the whole proof obligation and it is mechanical). But the
   *compiler* surface is an exponential exact search whose honest
   degradation path (verified upper bounds) must be maintained;
   that is materially more machinery than #4877's exact cover.
3. **"Real latency is not represented by the model"** - NOT MEASURED
   here, by design. All costs are in the issue's unit model (equal
   per-call cost, additive per-round launch cost). Whether real
   recognizer services have an L in the win band (roughly 2-8 call
   units on the witness) is an empirical question this spike does
   not touch.

Net: as a standalone artifact the policy compiler works, is exactly
verified where it claims optimality, and degrades honestly. As an
integration candidate, our evidence leans toward the issue's own
rejection branch for ordinary histories, with a carve-out: hosts
whose revision families are structured and whose packs are large
are exactly where the policy pays. Failure-with-knowledge, either
way - the numbers above are the deliverable.

## Honest limits and wrinkles

- Exact search is exponential. The heaviest single compile here
  (laminar16, width 3, R <= 4, L=4) took ~19 s in pure Python on this
  host; the full test suite takes ~2 minutes. At 32 classes a
  width-3 exact compile OOM-killed the test process twice during
  development (unbounded partition-cache growth; the cache is now
  capped, and a serial 32-class compile still peaked at ~954 MB).
  The n=32 bound check therefore runs on the greedy serial policy
  (which attains the bound) instead of an exact width-3 compile.
  Budgets degrade to verified upper bounds, never to silent
  optimality claims - but compile-time blowup past ~20 classes is
  a real cost of the exact approach.
- Greedy is not a safety net everywhere: at 32 classes, width 3,
  R <= 3, the greedy builder failed to produce any policy (its
  cell-count heuristic spends rounds it later needs), while the
  exact serial policy exists at Q=5. Reported, not patched over.
- Fixtures grammars8/tags6 are rebuilt from #4877's published
  RESULTS.md (its answer matrices), not from its code; the
  grammars8 bit-to-probe assignment follows the published probe
  order (+0, 0, _) - any permutation is an isomorphic matrix and
  does not change any cost.
- Identification is within the modeled candidate set only: a policy
  match identifies a behavior, not an arbitrary implementation,
  exactly as the issue states.
- PR #4877 was open (not merged) when this spike ran; the milestone's
  "consume #4877's output if accepted" is therefore satisfied at the
  level of its published answer matrices, not a merged artifact.

## Reproduce

```bash
cd spikes/w4966-interrogation-policy
python3 -m unittest test_policy -v     # 15 tests, ~2 min
python3 policy.py fixtures/laminar16.json
python3 crosscheck.py fixtures/grammars8.json
python3 sweep.py                       # rewrites sweep-results.json
```
