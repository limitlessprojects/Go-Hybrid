"""stream_kernel_verifier.py — finite-state stream kernel callback boundary verification.

Models callback boundaries as separate transitions on a finite transducer, verifying
that carry-phase preservation maintains exact stream equivalence across arbitrary
block partitioning while reset-phase violates it.
"""

from itertools import product


def step(q, block):
    emitted = [value for i, value in enumerate(block) if (q + i) % 3 == 0]
    return (q + len(block)) % 3, emitted


def run(values, mask, reset):
    edges = [0] + [i for i in range(1, len(values)) if mask & (1 << (i - 1))] + [len(values)]
    q, out = 0, []
    for left, right in zip(edges, edges[1:]):
        q, new = step(0 if reset else q, values[left:right])
        out.extend(new)
    return q, out


def verify_all_cases():
    cases = carry_misses = reset_misses = 0
    witness = None
    for n in range(1, 9):
        for values in product((0, 1), repeat=n):
            expected = list(values[::3])
            for mask in range(1 << (n - 1)):
                cases += 1
                c_res = run(values, mask, False)
                r_res = run(values, mask, True)
                c_match = c_res == (n % 3, expected)
                r_match = r_res[1] == expected
                if not c_match:
                    carry_misses += 1
                if not r_match:
                    reset_misses += 1
                    if witness is None:
                        witness = (n, values, mask, r_res[1], expected)
    return cases, carry_misses, reset_misses, witness