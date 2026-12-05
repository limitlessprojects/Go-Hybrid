#!/usr/bin/env python3
"""W-4966 G6 sweep: 60 seeded random fixtures x L in {0,1,2,4,8}.

Per PREREGISTRATION.md: seeds 4966000 upward, 4-10 candidates, 3-8
tests, uniform random bits; fixtures with <2 classes are discarded and
replaced by the next seed. A strict win beats BOTH baselines; a loss is
worse than EITHER baseline; anything else is a tie. Counts are reported
as measured - no pass threshold.
"""

import json
import random
import sys

import policy

L_VALUES = (0, 1, 2, 4, 8)


def gen_fixtures(count=60):
    fixtures = []
    seed = 4966000
    while len(fixtures) < count:
        rng = random.Random(seed)
        nc = rng.randint(4, 10)
        nt = rng.randint(3, 8)
        data = {"name": f"rand-{seed}",
                "candidates": [str(i) for i in range(nc)],
                "tests": [str(i) for i in range(nt)],
                "answers": [[rng.randint(0, 1) for _ in range(nt)]
                            for _ in range(nc)]}
        m = policy.Matrix(data)
        if m.n_classes >= 2:
            fixtures.append((seed, m))
        seed += 1
    return fixtures


def main():
    fixtures = gen_fixtures()
    totals = {"win": 0, "tie": 0, "loss": 0}
    vs_pack = {"win": 0, "tie": 0, "loss": 0}
    vs_serial = {"win": 0, "tie": 0, "loss": 0}
    losses_at_L4 = []
    rows_out = []
    nonoptimal = 0
    for seed, m in fixtures:
        _, pack = policy.min_pack(m.class_rows, m.n_tests)
        for L in L_VALUES:
            _, serial, _ = policy.compile_with_fallback(
                m.class_rows, m.n_tests, 1, m.n_tests, L)
            p_status, pol, _ = policy.compile_with_fallback(
                m.class_rows, m.n_tests, 3, 6, L)
            if p_status != "optimal":
                nonoptimal += 1
            pack_cost = len(pack) + L
            if pol < serial and pol < pack_cost:
                totals["win"] += 1
            elif pol > serial or pol > pack_cost:
                totals["loss"] += 1
            else:
                totals["tie"] += 1
            for table, base in ((vs_pack, pack_cost), (vs_serial, serial)):
                if pol < base:
                    table["win"] += 1
                elif pol > base:
                    table["loss"] += 1
                else:
                    table["tie"] += 1
            if L == 4 and pol > pack_cost:
                losses_at_L4.append(
                    {"seed": seed, "classes": m.n_classes,
                     "tests": m.n_tests, "policy": pol,
                     "pack": pack_cost, "serial": serial})
            rows_out.append({"seed": seed, "L": L, "serial": serial,
                             "pack": pack_cost, "policy": pol,
                             "policy_status": p_status})
    summary = {"fixtures": len(fixtures),
               "comparisons": len(rows_out),
               "totals_vs_both": totals,
               "vs_pack": vs_pack,
               "vs_serial": vs_serial,
               "nonoptimal_policy_results": nonoptimal,
               "losses_at_L4": losses_at_L4}
    print(json.dumps(summary, indent=1))
    with open("sweep-results.json", "w") as f:
        json.dump({"summary": summary, "rows": rows_out}, f, indent=1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
