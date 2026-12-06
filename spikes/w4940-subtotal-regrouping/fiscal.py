"""Second-consumer experiment for the W-4940 spike.

The issue asks: a summary was compiled for one named future question
(calendar months). A second consumer arrives with a different schedule
(fiscal periods starting on the 15th). Can the already-stored summary
answer it, or does the spike return a concrete pair of records proving
what the original storage decision lost?

Method: keep the calendar plan's stored summary (weekly totals + the
calendar extras) and ask the independent checker whether the fiscal
totals are determined by it. Where they are not, the checker derives
a witness from the kernel of an underdetermined week: two concrete
dated inputs with identical stored summaries and different fiscal
totals. The experiment also prices the alternatives: a plan compiled
for the fiscal schedule from scratch, and a plan compiled for both
consumers at once (consumer = the pair grouping).
"""
import datetime as dt
from fractions import Fraction

from fixtures import calendar_fixture, fiscal_fixture
from plan import Plan
from checker import Checker


def _first_witness(fx, ck):
    """Derive an indistinguishable pair from the first week whose
    fiscal split the stored summary does not determine."""
    all_indices = list(range(len(ck.extras)))
    for lab in ck.cell_labels:
        determined, nullspace, atoms = ck.cell_determinacy(lab, all_indices)
        here = {ck.consumer_labels[a] for a in atoms}
        if here <= determined:
            continue
        for v in nullspace:
            partial = {}
            for a, x in zip(atoms, v):
                if x:
                    c = ck.consumer_labels[a]
                    partial[c] = partial.get(c, Fraction(0)) + x
            if not any(val != 0 for val in partial.values()):
                continue
            den = 1
            for x in v:
                den = den * x.denominator // _gcd(den, x.denominator)
            pos, neg = {}, {}
            for a, x in zip(atoms, v):
                xi = int(x * den)
                if xi > 0:
                    pos[a] = xi
                elif xi < 0:
                    neg[a] = -xi
            return pos, neg
    return None


def _gcd(a, b):
    while b:
        a, b = b, a % b
    return a


def run_fiscal_experiment(year):
    cal = calendar_fixture(year)
    fx = fiscal_fixture(year)
    cal_plan = Plan(cal.n, cal.producer_labels, cal.consumer_labels)
    extras = cal_plan.extra_atom_sets()

    # Can the calendar-built summary answer the fiscal consumer?
    ck = Checker(fx.n, fx.producer_labels, fx.consumer_labels, extras)
    _all, per_label = ck.determinacy()
    determined_periods = sorted(s for s, ok in per_label.items() if ok)

    witness = None
    w = _first_witness(fx, ck)
    if w is not None:
        pos, neg = w
        amt_pos = [0] * fx.n
        amt_neg = [0] * fx.n
        for a, val in pos.items():
            amt_pos[a] = val
        for a, val in neg.items():
            amt_neg[a] = val
        stored_pos = ck.measure(amt_pos)
        stored_neg = ck.measure(amt_neg)
        assert stored_pos == stored_neg, "witness pair must share a summary"
        assert ck.direct(amt_pos) != ck.direct(amt_neg), \
            "witness pair must differ on fiscal totals"
        witness = {
            "positive": {str(fx.days[a]): v for a, v in sorted(pos.items())},
            "negative": {str(fx.days[a]): v for a, v in sorted(neg.items())},
            "fiscal_positive": {str(dt.date.fromordinal(c)): v
                                for c, v in ck.direct(amt_pos).items()},
            "fiscal_negative": {str(dt.date.fromordinal(c)): v
                                for c, v in ck.direct(amt_neg).items()},
        }

    # A plan compiled for the fiscal schedule from scratch.
    fiscal_plan = Plan(fx.n, fx.producer_labels, fx.consumer_labels)
    fck = Checker(fx.n, fx.producer_labels, fx.consumer_labels,
                  fiscal_plan.extra_atom_sets())
    fiscal_bound = fck.lower_bound()
    fiscal_det, _ = fck.determinacy()

    # A plan compiled for both consumers at once.
    pair_labels = list(zip(cal.consumer_labels, fx.consumer_labels))
    both_plan = Plan(fx.n, fx.producer_labels, pair_labels)
    bck = Checker(fx.n, fx.producer_labels, pair_labels,
                  both_plan.extra_atom_sets())
    both_bound = bck.lower_bound()
    both_det, _ = bck.determinacy()

    return {
        "year": year,
        "fiscal_periods": len(per_label),
        "answered_by_calendar_summary": len(determined_periods),
        "answered_period_starts": [str(dt.date.fromordinal(s))
                                   for s in determined_periods],
        "witness": witness,
        "fiscal_from_scratch": {
            "extras": len(fiscal_plan.extras),
            "lower_bound": fiscal_bound,
            "determinate": fiscal_det,
        },
        "both_consumers_plan": {
            "extras": len(both_plan.extras),
            "lower_bound": both_bound,
            "determinate": both_det,
        },
    }
