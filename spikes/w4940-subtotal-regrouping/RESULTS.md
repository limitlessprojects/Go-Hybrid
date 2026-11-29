# Spike Results: W-4940 (Issue #4940)

## Summary

Standalone verification spike for the Wildcard Track proposal
"Compile the extra subtotals that keep a future regrouping exact
after a task discards its input". The proposer ran a Python calendar
model and pre-registered exact claims (basis cases 366 + 365 + 365
pass; extra counter counts 9, 9, 10 for 2024/2025/2026; the 2026
count minimal within scalar linear measurements). This spike
re-derives the model independently from the issue text, adds the
four artifacts the proposal did not produce - a grouping-driven
generator, a generator-independent checker, emitted Go, and the
second-schedule experiment - and runs the both-totals comparison the
issue asks for. No Hybrid language or compiler change.

## Pre-registered expectations (from the issue, before running)

- Basis checks 366 + 365 + 365 all pass for 2024 / 2025 / 2026.
- Extra counter counts are 9, 9 and 10 respectively.
- For 2026 the count exactly 10 is minimal within scalar linear
  measurements (the proposer's perturbation argument).
- Removing any one saved subtotal produces a counterexample.
- The issue's diagnostic pair: moving one unit from Saturday
  31 January 2026 to Sunday 1 February 2026 preserves the weekly
  total and changes both monthly totals.

## Raw results (run 2026-11-29, Python 3, stdlib only)

```
== calendar plans (the issue's fixture) ==
2024: 366 days, 53 weeks, 9 extra subtotals
  basis inputs 366/366 recovered exactly; 200 seeded random inputs exact
  every extra has an ablation witness
  count 9 equals the independent lower bound 9 (any scalar linear measurements)
2025: 365 days, 53 weeks, 9 extra subtotals
  basis inputs 365/365 recovered exactly; 200 seeded random inputs exact
  every extra has an ablation witness
  count 9 equals the independent lower bound 9
2026: 365 days, 53 weeks, 10 extra subtotals
  basis inputs 365/365 recovered exactly; 200 seeded random inputs exact
  every extra has an ablation witness
  count 10 equals the independent lower bound 10
== information equivalence with both-totals ==
2024/2025/2026: weekly+monthly and weekly+extras span the same space
  (ranks 62, 62, 63) - same information, different form
== second consumer: fiscal periods from the 15th ==
2024: calendar summary answers 1/13 fiscal periods exactly
  witness pair: {2024-02-15: 1} vs {2024-02-12: 1}
2025: calendar summary answers 1/13 fiscal periods exactly
  witness pair: {2025-01-15: 1} vs {2025-01-13: 1}
2026: calendar summary answers 0/13 fiscal periods exactly
  witness pair: {2026-01-15: 1} vs {2026-01-12: 1}
  fiscal plan from scratch: 9 / 10 / 11 extras (2024/2025/2026), each
  equal to its independent lower bound
  both-consumers plan: 18 / 19 / 21 extras, each minimal
== both-totals baseline ==
2024: specialized 62 counters, 1.093 increments/record |
      both-totals 65 counters, 2.000 increments/record |
      both-consumers plan 71 counters
2025: specialized 62 counters, 1.088 increments/record |
      both-totals 65 counters, 2.000 increments/record |
      both-consumers plan 72 counters
2026: specialized 63 counters, 1.099 increments/record |
      both-totals 65 counters, 2.000 increments/record |
      both-consumers plan 74 counters
ALL CHECKS PASSED
```

Unit tests: 15 ran, all passed (`python3 -m unittest discover -s
tests`), including basis-exhaustive recovery for all three years,
ablation witnesses validated as concrete input pairs, the issue's
diagnostic pair, a non-calendar toy regrouping (the generator is
grouping-driven, not calendar-hardcoded), checker rejection of
incomplete / redundant / cross-cell plans, and a simulation of the
emitted Go replayed from its own parsed tables.

## Reading the results

**The proposer's claims reproduce exactly.** All three basis counts
and all three counter counts match, and the independent checker
strengthens the minimality claim: the lower bound it derives
(rank([P;C]) - rank(P), computed mod two large primes) is the
minimum over ALL scalar linear measurements of any shape, and the
prefix construction meets it in every year - 9, 9, 10, no slack.

**The second consumer is lost, and here is the proof.** A summary
compiled for calendar months answers 0 of 13 fiscal periods (15th to
14th) exactly in 2026, and 1 of 13 in 2024 and 2025 (in each case the
one period whose part inside the year is a union of whole weeks:
the period starting 2023-12-15 in 2024, the one starting 2025-12-15
in 2025). The witness is
concrete: one unit on 2026-01-15 versus one unit on 2026-01-12 -
same week, same calendar month, identical stored summary, different
fiscal totals. No recovery function can separate them; the
information was never stored. Had the fiscal question been named in
advance it would have cost 11 extra subtotals; naming both questions
costs 21, each provably minimal. Existing stored totals cannot
retroactively acquire the missing split - which is the issue's
point, now with a pair of records attached.

**The both-totals comparison is closer than expected.** Weekly +
monthly and weekly + extras span the same space (equal ranks in all
three years): for THIS consumer, both-totals stores nothing the
compiled plan lacks, and the plan stores nothing both-totals lacks.
What specialization actually buys on this fixture:

- State: 63 vs 65 counters in 2026 (62 vs 65 in 2024/2025) - a
  saving of 2-3 counters, about 3-5%.
- Operations: about 1.09-1.10 increments per record vs exactly 2,
  because only records inside a saved prefix (36 of 365 days in
  2026) pay the second increment.
- Auditability: both-totals stores the consumer's answers
  themselves, readable without trusting any recovery code; the
  plan's extras are meaningless without the plan and the recovery
  function that were checked against it.

And what it does not buy: flexibility. Both stored forms lose the
fiscal schedule identically (same information, same blind spot). If
the practical case for specialization rests on state or operations
alone, this fixture says the margin is real but small; the honest
verdict by the issue's own decision rule is that the mechanism
belongs in a library with the checker attached, so the storage
decision - and exactly what it forfeits - is exposed to the author
before a migration, which is the part of the proposal this spike
found genuinely load-bearing.

## Notes on the witnesses

Every ablation witness and every fiscal witness in this spike is a
pair of nonnegative integer inputs, derived by the checker from the
kernel of the relevant stored system and re-verified end to end:
identical stored summaries, different true consumer totals. The
fiscal witnesses move a unit inside one week and one calendar month
(February 2024: the 12th to the 15th; January 2025 and 2026: the
12th/13th to the 15th), which is why no calendar-shaped summary can
see them move.
