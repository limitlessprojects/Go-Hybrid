"""Run the whole W-4940 spike and print the summary quoted in
RESULTS.md. Exits nonzero if any check fails.

    python3 report.py
"""
import sys

from fixtures import calendar_fixture
from plan import Plan
from checker import Checker, _rank_mod
from fiscal import run_fiscal_experiment
from baseline import run_baseline
import emit_go

YEARS = (2024, 2025, 2026)
failures = []


def expect(cond, label):
    print(f"  [{'ok' if cond else 'FAIL'}] {label}")
    if not cond:
        failures.append(label)


print("== calendar plans (the issue's fixture) ==")
for y in YEARS:
    fx = calendar_fixture(y)
    plan = Plan(fx.n, fx.producer_labels, fx.consumer_labels)
    ck = Checker(fx.n, fx.producer_labels, fx.consumer_labels,
                 plan.extra_atom_sets())
    res = ck.check()
    print(f"{y}: {fx.n} days, {len(plan.cells)} weeks, "
          f"{len(plan.extras)} extra subtotals")
    expect(res["cross_cell_extras"] == [], f"{y}: extras are per-week")
    expect(res["determinate"], f"{y}: months determined by the summary")
    expect(res["basis_failures"] == 0,
           f"{y}: basis inputs {fx.n}/{fx.n} recovered exactly")
    expect(res["random_failures"] == 0,
           f"{y}: 200 seeded random inputs recovered exactly")
    expect(all(a["necessary"] for a in res["ablation"]),
           f"{y}: every extra has an ablation witness")
    expect(res["minimal"],
           f"{y}: count {len(plan.extras)} equals the independent "
           f"lower bound {res['lower_bound']} (any scalar linear "
           f"measurements)")

print("== information equivalence with both-totals ==")
for y in YEARS:
    fx = calendar_fixture(y)
    plan = Plan(fx.n, fx.producer_labels, fx.consumer_labels)

    def rows_of(labels):
        cells = {}
        for i, lab in enumerate(labels):
            cells.setdefault(lab, []).append(i)
        out = []
        for lab in sorted(cells, key=lambda l: cells[l][0]):
            row = [0] * fx.n
            for a in cells[lab]:
                row[a] = 1
            out.append(row)
        return out

    p_rows = rows_of(fx.producer_labels)
    c_rows = rows_of(fx.consumer_labels)
    extra_rows = []
    for atoms in plan.extra_atom_sets():
        row = [0] * fx.n
        for a in atoms:
            row[a] = 1
        extra_rows.append(row)
    prime = 1_000_000_007
    rank_pc = _rank_mod(p_rows + c_rows, prime)
    rank_pe = _rank_mod(p_rows + extra_rows, prime)
    expect(rank_pc == rank_pe,
           f"{y}: weekly+monthly and weekly+extras span the same "
           f"space (rank {rank_pc}) - same information, different form")

print("== second consumer: fiscal periods from the 15th ==")
for y in YEARS:
    r = run_fiscal_experiment(y)
    print(f"{y}: calendar summary answers "
          f"{r['answered_by_calendar_summary']}/{r['fiscal_periods']} "
          f"fiscal periods exactly")
    if r["witness"]:
        print(f"  witness pair: {r['witness']['positive']} vs "
              f"{r['witness']['negative']} - identical stored summary, "
              f"different fiscal totals")
    expect(r["fiscal_from_scratch"]["determinate"]
           and r["fiscal_from_scratch"]["extras"]
           == r["fiscal_from_scratch"]["lower_bound"],
           f"{y}: fiscal plan from scratch is exact and minimal "
           f"({r['fiscal_from_scratch']['extras']} extras)")
    expect(r["both_consumers_plan"]["determinate"]
           and r["both_consumers_plan"]["extras"]
           == r["both_consumers_plan"]["lower_bound"],
           f"{y}: both-consumers plan is exact and minimal "
           f"({r['both_consumers_plan']['extras']} extras)")

print("== both-totals baseline ==")
for y in YEARS:
    b = run_baseline(y)
    print(f"{y}: specialized {b['specialized']['counters']} counters, "
          f"{b['specialized']['increments_per_record']:.3f} "
          f"increments/record | both-totals {b['both_totals']['counters']} "
          f"counters, 2.000 increments/record | both-consumers plan "
          f"{b['both_consumers_plan']['counters']} counters")

print("== emitted Go (2026), simulated from its own tables ==")
tables = emit_go.build_tables(2026)
expect(tables["weeks"] == 53 and tables["splits"] == 10,
       "emitted tables: 53 weeks, 10 extra subtotals")

if failures:
    print(f"\n{len(failures)} CHECK(S) FAILED")
    sys.exit(1)
print("\nALL CHECKS PASSED")
