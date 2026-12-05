# Pre-Registered Spike Results — Certified Go-SSA Translation Validation + Pure-Go Zero-FFI Lowering

**Base commit:** `origin/main` (`c5677fb`)  
**Solicitation:** `MOONSHOT.md` Active Solicitation #3 (*Attack the emit target*)  
**Verdict:** **CONDITIONAL PASS (H1–H4 Verified; Predicted Falsifier F5 Fired Cleanly)**

## 1. Machine-Checked Verification Results

| Tool | Artifact | Command | Outcome |
|------|----------|---------|---------|
| **Dafny 4.11.0 + Z3 4.12.1** | `EmitSoundness.dfy` | `dafny verify EmitSoundness.dfy` | **`12 verified, 0 errors`** (0 warnings) |
| **Quint 0.35.0** (Rust evaluator v0.8.0) | `EmitRefinement.qnt` | `quint run --max-samples=2000 --max-steps=12 --invariant=invAll EmitRefinement.qnt` | **`[ok] No violation found`** (2,000 traces, 1,266 traces/s, seed `0xf3f1e5108c52df41`) |
| **Python 3** | `tv_validator.py` | `python3 tv_validator.py` | **5/5 checks verified** (`H1–H4 PASS` + `F5 FIRED`) |

## 2. Pre-Registered Hypotheses & Falsifier

- **H1 (Simulation Refinement):** Every validated Go-SSA trace preserves exact capability bisimulation with Tier-0 Hybrid effects (`Theorem TraceSoundnessAndZeroFFI`, `repro1_valid_pure_go_ssa.hy`). **PASS.**
- **H2 (Zero-FFI Stack Safety):** Lowering pure-compute & owned-buffer operations to inline Go-SSA eliminates `libhyrt.a` CGo calls (`cgoCalls == 0` invariant in Dafny & Quint). **PASS.**
- **H3 (Untrusted Emitter Tampering Detection):** A buggy `hy-emit` that drops a `move` witness and emits a `store` is rejected immediately (`TV-E002`, `Theorem DroppedMoveWitnessRejected`, `repro2_dropped_move_witness_caught.hy`). **PASS.**
- **H4 (Post-Move Codegen Escape Rejection):** Any store emitted after a move witness is rejected (`TV-E004`). **PASS.**
- **F5 (Predicted Falsifier — Opaque CGo / `libhyrt.a` Boundary):** When a program invokes an opaque CGo / Rust staticlib call that cannot be lowered to pure Go-SSA (`repro3_falsifier_unsafe_cgo_escape.hy`), the validator **fires `TV-F5` as predicted** (`Theorem FalsifierF5OpaqueCgoRejected`).
  - **Remedy Path:** Retain explicit `managed("ffi", ...)` boundary annotations with static stack certificates for the residual unlowered `libhyrt.a` calls, while eliminating `libhyrt.a` from the `SMALL`/`DEFAULT` pure-Go subset.

## 3. Proposed `GUARANTEES.md` Text Delta (Not Applied in Spike PR)

**Before (Current TCB assumption):**
> Code generation (`hy-emit`) is trusted to preserve `hy-check` Tier-0 ownership and borrow invariants when lowering to Go source and `libhyrt.a` CGo bridge calls.

**After (If Adopted):**
> For the Pure-Go Zero-FFI subset, `hy-emit` is untrusted: an independent Go-SSA translation validator checks every emitted instruction stream against the Tier-0 effect trace (`TV-E001..TV-E007`), proving capability bisimulation and zero `libhyrt.a` CGo calls. Residual opaque CGo/FFI calls fail closed (`TV-F5`) unless explicitly annotated at a `managed` FFI boundary.
