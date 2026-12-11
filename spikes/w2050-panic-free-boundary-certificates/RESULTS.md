# W-2050 Spike Results — panic_free Boundary Certificates (#5312)

## Pre-Registered Hypothesis

A straight-line Rust boundary leaf over a fixed-width integer domain can be
certified **panic-free on every admitted input** by an interval +
relational-bound verifier that runs in linear time over the leaf IR — with
zero runtime instructions added to the `Cross1S` trampoline. Today Row 18
(`panic = abort` at the boundary) turns one slice OOB, overflow, `MIN / -1`,
or `.unwrap()` into a whole-process SIGABRT that Go's `recover()` cannot
isolate.

## Pre-Registered Falsifiers

| ID | Falsifier | Status after this spike |
|---|---|---|
| **F1 (Soundness)** | Any certified leaf whose concrete evaluation takes a panic (or whose compiled `.o` later retains a reachable `core::panicking::*` call) falsifies the verifier. | **Not fired.** 0 false accepts across 14,400 exhaustive concrete states; the `.o`-symbol leg is deferred to M1 (needs `rustc` MIR integration). |
| **F2 (Expressiveness)** | If < 50% of actual `hyrt` boundary leaves certify without unnatural checked-arithmetic noise, publish that ratio honestly as failure-with-knowledge in MOONSHOT.md. | **Deferred.** The verifier accepts all 8 reference positives, but the real `hyrt` leaf census has not run yet. |

## Run (2026-12-08, Python 3.9, stdlib only)

```text
$ python3 panic_free_cert.py
N1_add_overflow            | cert=REJECT | states= 1024 | concrete_panics= 256 | consistent | pc=0: interval Interval(lo=-16, hi=15) straddles zero; branch split required
N2_mul_overflow            | cert=REJECT | states= 1024 | concrete_panics= 773 | consistent | pc=0: interval Interval(lo=-16, hi=15) straddles zero; branch split required
N3_div_by_zero             | cert=REJECT | states= 1024 | concrete_panics=  16 | consistent | pc=1: div by possible zero Interval(lo=-16, hi=15)
N4_div_min_neg1            | cert=REJECT | states= 1024 | concrete_panics=   0 | conservative-reject | pc=2: div signed MIN / -1 overflow (Interval(lo=-16, hi=15), Interval(lo=-4, hi=-1))
N5_mod_min_neg1            | cert=REJECT | states= 1024 | concrete_panics=   0 | conservative-reject | pc=2: mod signed MIN / -1 overflow (Interval(lo=-16, hi=15), Interval(lo=-4, hi=-1))
N6_index_missing_ge0       | cert=REJECT | states= 1024 | concrete_panics= 376 | consistent | pc=1: negative len/index possible (Interval(lo=-16, hi=15), Interval(lo=-16, hi=14))
N7_index_oob_upper         | cert=REJECT | states= 1024 | concrete_panics= 136 | consistent | pc=2: index Interval(lo=0, hi=15) not proven < n=Interval(lo=0, hi=15)
N8_explicit_unwrap         | cert=REJECT | states=   32 | concrete_panics=  32 | consistent | pc=0: explicit panic/unwrap forbidden
P1_bounded_add             | cert=ACCEPT | states= 1024 | concrete_panics=   0 | consistent | certified panic-free
P2_guarded_sub             | cert=ACCEPT | states= 1024 | concrete_panics=   0 | consistent | certified panic-free
P3_small_mul_add           | cert=ACCEPT | states= 1024 | concrete_panics=   0 | consistent | certified panic-free
P4_guarded_pos_div         | cert=ACCEPT | states= 1024 | concrete_panics=   0 | consistent | certified panic-free
P5_neg_div_avoid_min       | cert=ACCEPT | states= 1024 | concrete_panics=   0 | consistent | certified panic-free
P6_guarded_slice_index     | cert=ACCEPT | states= 1024 | concrete_panics=   0 | consistent | certified panic-free
P7_const_len_index         | cert=ACCEPT | states=   32 | concrete_panics=   0 | consistent | certified panic-free
P8_dead_branch_div         | cert=ACCEPT | states= 1024 | concrete_panics=   0 | consistent | certified panic-free

SUMMARY: 8/8 positives certified, 14400 exhaustive concrete states checked, 0 false accepts, 2 conservative rejects.
```

```text
$ python3 -m unittest discover -s tests -p "test_*.py"
Ran 19 tests in 0.015s

OK
```

## What the 2 conservative rejects mean (honesty notes)

- **N4/N5 (`MIN / -1`)**: the certificate rejects because the dividend
  interval contains `MIN` while the divisor interval contains `-1`; under
  two's-complement wrapping, `MIN / -1` itself wraps instead of trapping,
  so the concrete oracle sees no *trap* — but a wrapping `MIN` leaving the
  declared domain is exactly the bug class the certificate exists to catch.
  The verifier is conservative here by design (a straddle-free split, e.g.
  `guard_ge a 0`, would certify).
- The single-interval `guard_ne_zero` refuses straddling intervals
  (requires an explicit branch split) — documented false-reject friction
  from the issue's cost-honesty section.

## Cost

- Verifier: one linear pass over the leaf IR (`O(#ops)`), intervals only —
  no runtime instructions on the trampoline hot path.
- Oracle: exhaustive over the 5-bit domain `[-16, 15]` (used only to
  falsify, never at compile time).

## Next (if accepted for M1/M2)

1. Certificate format ↔ `rustc` MIR lowering for real `hyrt` leaves.
2. Link-time no-panic symbol audit (`core::panicking::*` reachability in
   the optimized object file), falsifier F1's second leg.
3. Publish the F2 certifiability ratio over the actual `hyrt` leaf census.
