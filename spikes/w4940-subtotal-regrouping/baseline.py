"""Both-totals baseline for the W-4940 spike.

The issue's own decision rule: compare the compiled plan against
maintaining both sets of totals directly (weekly + monthly), on state,
operations and auditability, including across a second schedule. If
specialization has no practical benefit, publish that outcome.

State and operations are counted exactly from the fixtures:
- specialized: one counter per week + one per extra subtotal; a record
  costs 1 counter increment, plus 1 more if its day lies inside a
  saved prefix (expected increments per record = 1 + prefix days /
  days in year, for uniform record dates).
- both-totals: one counter per week + one per month; every record
  costs exactly 2 increments.
- both-consumers plan: the plan compiled for the (month, fiscal)
  pair grouping - the specialized answer if BOTH questions are named
  in advance.

Auditability is not a number and is reported as text in RESULTS.md:
both-totals stores the consumer's answers themselves; a compiled plan
stores derived state whose meaning depends on the plan and the
recovery function being the ones that were checked.
"""
from fixtures import calendar_fixture
from plan import Plan
from fiscal import run_fiscal_experiment


def run_baseline(year):
    cal = calendar_fixture(year)
    plan = Plan(cal.n, cal.producer_labels, cal.consumer_labels)
    weeks = len(plan.cells)
    months = len({c for c in cal.consumer_labels})
    prefix_days = sum(len(atoms) for _lab, atoms in plan.extras)
    fiscal = run_fiscal_experiment(year)
    return {
        "year": year,
        "weeks": weeks,
        "months": months,
        "specialized": {
            "counters": weeks + len(plan.extras),
            "extras": len(plan.extras),
            "increments_per_record": 1 + prefix_days / cal.n,
        },
        "both_totals": {
            "counters": weeks + months,
            "increments_per_record": 2.0,
        },
        "both_consumers_plan": {
            "counters": weeks + fiscal["both_consumers_plan"]["extras"],
            "extras": fiscal["both_consumers_plan"]["extras"],
        },
        "fiscal_periods": fiscal["fiscal_periods"],
        "fiscal_answered": {
            "specialized": fiscal["answered_by_calendar_summary"],
            "both_totals": fiscal["answered_by_calendar_summary"],
            "both_consumers_plan": fiscal["fiscal_periods"],
        },
    }
