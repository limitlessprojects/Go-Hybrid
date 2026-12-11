# Spike: Proof-Carrying Tier-0 Kernel (`Tier0Kernel.dfy`)

**Sacred cow attacked:** `GUARANTEES.md` §9.2 & Active Solicitation #2 (*"Replace the borrow-checker machinery"* — specifically, trusting the entire ~2.5 MB hand-written Rust `hy-check` crate as the soundness Trusted Computing Base (TCB)).

## Core Idea

Instead of trusting 25+ Rust source files (`lib.rs`, `loans.rs`, `sendability.rs`, `builtins.rs`, `foreign.rs`, `freeze.rs`, ...) to have zero soundness omissions, **demote `hy-check` to an untrusted certificate producer** and gate `hy-emit` behind a **<120-line Dafny-verified Proof-Carrying Ownership Kernel (`CheckStep` / `VerifyTrace`)**:

1. `hy-check` runs its existing rich inference and diagnostics, and emits a flat, canonical per-step ownership/effect certificate trace (`AllocMut`, `AllocConst`, `ReadRegion`, `WriteRegion`, `MoveToTask`, `ForeignCallback`).
2. Before emitting Go, a tiny kernel extracted from `Tier0Kernel.dfy` (machine-verified by **Dafny 4.11.0 + Z3 4.12.1**, `9 verified, 0 errors` in `1.61s`) independently checks `VerifyTrace(InitState(), trace)`.
3. If `hy-check` ever misses a mutator (as actually happened in `#5048` for `append` in A5 callbacks and `#5050` for `hex.decode`/`json.unmarshal`/`strconv.append_*`), the kernel rejects the invalid certificate before codegen can emit racy Go.

## Reproducing Locally

```bash
# 1. Machine-check the Tier-0 soundness theorems (InitValid, CheckStepPreservesValid,
#    NoDataRaceAcrossBoundaries, UseAfterMoveRejected, TraceSoundness)
dafny verify spikes/w-pcc-verified-tier0-kernel/Tier0Kernel.dfy

# 2. Run the 5-check pre-registered falsifier battery against the 3 minimal .hy repros
python3 spikes/w-pcc-verified-tier0-kernel/pcc_verifier.py
```

## Files

- `Tier0Kernel.dfy` — Compilable Dafny 4.11.0 specification & 5 machine-checked soundness theorems (`9 verified, 0 errors`).
- `pcc_verifier.py` — Zero-dependency executable kernel runner & 5-check pre-registered falsifier battery (`H1`, `H2`, `H3a`, `H3b`, `F4`).
- `repros/` — 3 minimal `.hy` programs (`repro1_a5_append_race.hy`, `repro2_const_foreign_write.hy`, `repro3_clean_move.hy`).
- `RESULTS.md` — Pre-registered hypotheses, exact measurements, before/after `GUARANTEES.md` row text, and honest cost/falsifier findings.
