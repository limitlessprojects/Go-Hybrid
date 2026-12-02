# Spike: Certified Go-SSA Translation Validation + Pure-Go Zero-FFI Lowering

**Target:** `MOONSHOT.md` Active Solicitation #3 (*Attack the emit target* — untrusted plain-Go source emission + the `libhyrt.a` CGo/Rust staticlib boundary).

## Sacred Cow Killed
Today `hy-emit` is inside the Trusted Computing Base (TCB): `hy-check` proves Tier-0 ownership/borrow/freeze invariants on Hybrid AST, and we *trust* that `hy-emit` preserves them when emitting plain Go source and `libhyrt.a` CGo bridge calls. If `hy-emit` drops a move witness, reorders a store, or emits a CGo call with an understated stack budget, Tier-0 soundness is silently violated.

This spike removes `hy-emit` from the TCB by pairing:
1. **An independent Go-SSA Translation Validator** (`EmitSoundness.dfy`, `EmitRefinement.qnt`, `tv_validator.py`) that checks emitted Go-SSA instruction streams against Tier-0 Hybrid effect traces.
2. **Pure-Go Zero-FFI Lowering** for `SMALL`/`DEFAULT` pure-compute & owned-buffer operations, eliminating `libhyrt.a` CGo stack-budget hazards on the lowered subset.

## Artifacts (Strictly Scoped to `spikes/w-certified-go-ssa-emit/`)
- `EmitSoundness.dfy` — Machine-checked **Dafny 4.11.0 + Z3 4.12.1** inductive proof (`12 verified, 0 errors`, 0 warnings) of single-step refinement, trace soundness, untrusted-emitter tampering rejection, and Falsifier F5.
- `EmitRefinement.qnt` — **Quint 0.35.0** temporal state-machine spec verifying `invBisimulation ∧ invZeroCgo ∧ invNoViolation` over 2,000 randomized traces (`0 violations`).
- `tv_validator.py` — Executable validator verifying 5 pre-registered hypotheses (`H1–H4` + predicted Falsifier `F5`) across 3 minimal `.hy` repros in `repros/`.
- `RESULTS.md` — Full pre-registered measurements, falsifier analysis, and proposed before/after `GUARANTEES.md` text delta.

## Reproduce
```bash
dafny verify spikes/w-certified-go-ssa-emit/EmitSoundness.dfy
quint typecheck spikes/w-certified-go-ssa-emit/EmitRefinement.qnt
quint run --max-samples=2000 --max-steps=12 --invariant=invAll spikes/w-certified-go-ssa-emit/EmitRefinement.qnt
python3 spikes/w-certified-go-ssa-emit/tv_validator.py
```
