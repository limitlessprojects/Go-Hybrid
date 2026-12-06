# Results — Proof-Carrying Tier-0 Kernel Spike

## 1. Pre-Registered Hypotheses & Falsifiers

| ID | Target | Pre-Registered Prediction | Outcome |
|----|--------|---------------------------|---------|
| **T1–T5** | `Tier0Kernel.dfy` (`dafny verify`) | Dafny 4.11.0 + Z3 4.12.1 proves `InitValid`, `CheckStepPreservesValid`, `NoDataRaceAcrossBoundaries`, `UseAfterMoveRejected`, and `TraceSoundness` with `0 errors`. | **PASS** — `9 verified, 0 errors` in `1.614s` wall clock. |
| **H1** | `repros/repro1_a5_append_race.hy` | PCC kernel rejects `append(buf, 1)` inside an unmanaged foreign callback (`HYB-E3013`). | **PASS** — Rejected (`HYB-E3013: unmanaged foreign callback mutates captured region 1`). |
| **H2** | `repros/repro2_const_foreign_write.hy` | PCC kernel rejects `hex.decode(dst, src)` mutating a `const` slice (`HYB-E3006`). | **PASS** — Rejected (`HYB-E3006: cannot mutate const region 2`). |
| **H3a/b** | `repros/repro3_clean_move.hy` | PCC kernel accepts clean `move(buf)` into a worker `task`, and rejects subsequent use-after-move in the caller. | **PASS** — Clean move accepted; post-move read rejected (`perm=FrozenMoved`). |
| **F4 (Falsifier)** | Opaque third-party Go function with unannotated interior mutation | **Predicted to fire:** PCC alone cannot synthesize missing effect summaries for arbitrary opaque foreign Go packages; must fail-closed and require `managed("...", "interop")` (or a signed Go-side effect manifest). | **FIRED AS PREDICTED** — `FALSIFIER-F4: opaque foreign Go call without effect summary requires managed('...', 'interop')`. |

## 2. Exact Verification Output

```text
$ dafny verify spikes/w-pcc-verified-tier0-kernel/Tier0Kernel.dfy
Dafny program verifier finished with 9 verified, 0 errors
real 0m1.614s

$ python3 spikes/w-pcc-verified-tier0-kernel/pcc_verifier.py
H1 (Repro 1 A5 append race):       REJECTED as expected -> HYB-E3013: unmanaged foreign callback mutates captured region 1
H2 (Repro 2 const foreign write):  REJECTED as expected -> HYB-E3006: cannot mutate const region 2
H3a (Repro 3 clean move):          ACCEPTED as expected -> ACCEPTED
H3b (Repro 3 use-after-move):      REJECTED as expected -> task 0 lacks read permission on region 3 (perm=FrozenMoved)
F4 (Predicted falsifier — opaque): FIRED as predicted   -> FALSIFIER-F4: opaque foreign Go call without effect summary requires managed('...', 'interop')
ALL 5 PRE-REGISTERED CHECKS PASSED.
```

## 3. Proposed Before / After `GUARANTEES.md` Row Text

**Before (`GUARANTEES.md` §9.2):**
> *"Every soundness claim in this document is backed by the Rust checker (`hy-check`) and its adversarial corpus. That claim is exactly as strong as the checker and its corpus prove it to be."*

**After (with PCC Kernel enabled):**
> *"Every Tier-0 ownership, `const`-immutability, and A5 foreign-escape claim is backed by an independent, machine-verified Proof-Carrying Ownership Kernel (`Tier0Kernel.dfy`, proved in Dafny/Z3). `hy-check` is an untrusted certificate producer; `hy-emit` refuses code generation unless `VerifyTrace` accepts the emitted certificate. Opaque third-party Go functions without a verified effect summary fail closed to `managed(\"...\", \"interop\")`."*

## 4. Honest Cost & Learning Summary

- **TCB reduction:** Shrinks the Tier-0 soundness TCB from ~2.5 MB of hand-written Rust (`hy-check`) to **~120 lines of compilable Dafny** (`CheckStep` + `VerifyTrace`), verified in `<2s`.
- **What still costs engineering effort:**
  1. Emitting structured region/effect certificates from `hy-check` MIR/AST lowering (~400–600 LOC in `hy-check`, zero new language syntax).
  2. **Falsifier F4 lesson:** The kernel guarantees that *given accurate effect annotations*, no race slips through `hy-check` logic bugs — but **effect extraction at the Go FFI boundary remains a distinct trust boundary**. Either third-party Go packages must be checked by a Go AST side-effect summarizer (`go/ssa`), or they must fail closed to `managed("...", "interop")` (converging with the interop boundary finding in W-022).
