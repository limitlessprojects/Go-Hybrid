# W-4940 spike: compile the extra subtotals that keep a future regrouping exact

Issue: [#4940](https://github.com/limitlessprojects/Go-Hybrid/issues/4940)
(Wildcard Track) - "Compile the extra subtotals that keep a future
regrouping exact after a task discards its input."

## The contract

A producer task consumes dated integer records and discards them. The
stored summary is one total per producer group (here: Monday-Sunday
weeks clipped to the year). A downstream consumer needs totals under
a different grouping (here: calendar months). The compiler is given
both grouping functions and the date range, and must choose extra
subtotals to store so that every consumer total stays exactly
recoverable from the summary alone.

## What this spike does

It builds the review spike the issue proposes, as a standalone
library-level experiment (no change to the Hybrid language):

- `plan.py` - the generator. Grouping-driven, not calendar-driven:
  it walks each producer cell in atom order, splits it into maximal
  runs of equal consumer label, and saves the prefix subtotal ending
  at every run boundary but the last. Recovery differences the
  prefixes back into run amounts.
- `checker.py` - a plan checker independent of the generator (no
  shared code; groupings are the shared input, algorithms are not).
  It decides determinacy per producer cell by exact rational linear
  algebra, replays recovery against direct totals on every basis
  input and seeded random inputs, proves every saved subtotal
  necessary by exhibiting an ablation witness pair, and compares the
  plan's count against a lower bound it derives itself -
  rank([P;C]) - rank(P) - the minimum over ALL scalar linear
  measurements, not just prefixes.
- `emit_go.py` + `emitted/` - plain Go for the weekly reducer and
  the recovery function for the 2026 fixture, generated from the
  verified plan, with the int64 overflow contract stated up front.
- `fiscal.py` - the second-consumer experiment: can the summary
  compiled for calendar months answer fiscal periods that start on
  the 15th? (Answer: almost never - with a concrete pair of dated
  inputs proving what was lost. See RESULTS.md.)
- `baseline.py` - the both-totals comparison the issue asks for:
  state, operations, and what each stored form can still answer.
- `report.py` - runs everything and prints the summary in RESULTS.md.

## Run

```bash
python3 report.py                               # full spike summary
python3 -m unittest discover -s tests -v        # 15 tests
python3 emit_go.py                              # regenerate emitted/
```

Python 3 standard library only.

## Overflow contract

The model is exact over mathematical integers. The emitted Go uses
int64 and is exact provided the sum of absolute amounts over the
whole date range stays below 2^63; with at most 366 days, keeping
every day's absolute total below 2^54 keeps every partial sum
(weekly, subtotal, monthly, yearly) below 2^63 in magnitude.

## Verification level, honestly

The Python side is fully executed here: generator, independent
checker, fiscal experiment, baseline, and a simulation of the
emitted Go that parses the emitted tables back and replays the Go
code's exact operations on basis and random inputs. The emitted Go
itself was NOT compiled on the machine that produced this spike (no
Go toolchain there); it is verified by construction and by that
simulation, and the repository CI is its compile gate.

## What this spike does not claim

Fixed civil dates and additive integer amounts only, per the issue's
cost-honesty bounds. Calendar and time-zone changes, means with
missing data, and distinct counts need different contracts. The
calendar is a fixture; the claims are about the generator/checker
pair and the measured trade-offs, not about a Hybrid compiler pass,
which does not exist here.
