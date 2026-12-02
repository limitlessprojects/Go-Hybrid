# Pre-Registered Spike Results — Machine-Checked Heap-Freedom (`@noalloc`)

**Base commit:** `origin/main` (`c5677fb`)  
**Solicitation:** `MOONSHOT.md` Active Solicitation #4 (*"Impossible" guarantees — Heap-freedom proofs*)  
**Verdict:** **CONDITIONAL PASS (H1–H3 Verified Against Real `go1.26.9` Escape Analysis; Predicted Falsifier F4 Fired Cleanly)**

## 1. Machine-Checked & Empirical Verification Results

| Tool | Artifact | Command | Outcome |
|------|----------|---------|---------|
| **Dafny 4.11.0 + Z3 4.12.1** | `HeapFreedom.dfy` | `dafny verify HeapFreedom.dfy` | **`10 verified, 0 errors`** (0 warnings) |
| **Go `go1.26.9` (`-gcflags="-m"`)** | `heap_freedom_check.py` | `python3 heap_freedom_check.py` | **3/3 empirical checks verified** (`repro1`: 0 escapes, `repro2`: 0 escapes, `repro3` Falsifier F4: 3 real Go heap escapes caught) |

## 2. Exact `go build -gcflags="-m"` Output
```text
[PASS] repro1_stack_only_noalloc.hy: 0 heap escapes verified by `go build -gcflags=-m`
[PASS] repro2_stack_scratch_loop.hy: 0 heap escapes verified by `go build -gcflags=-m`
[PASS] F4 FIRED (repro3_falsifier_interface_escape.hy): 3 real Go heap escapes detected:
       repro3/main.go:12:2: moved to heap: captured
       repro3/main.go:13:9: func literal escapes to heap
       repro3/main.go:21:14: v escapes to heap
```

## 3. Pre-Registered Hypotheses & Falsifier

- **H1 (Inductive Zero-Heap Soundness):** `Theorem TraceHeapFreedom` proves `heapAllocs == 0` and lexical stack-frame dominance (`depth <= frameDepth`) for any admitted `@noalloc` trace. **PASS.**
- **H2 (Pointer-Borrow Stack Preservation):** `repro1_stack_only_noalloc.hy` (`//go:noinline` `dot(&a, &b)`) compiles under `go1.26.9 -gcflags="-m"` with **0 heap escapes**. **PASS.**
- **H3 (Fixed-Array Loop Scratch Preservation):** `repro2_stack_scratch_loop.hy` (`var buf [16]int` in loop) compiles under `go1.26.9 -gcflags="-m"` with **0 heap escapes**. **PASS.**
- **F4 (Predicted Falsifier — Interface Boxing & Closure Capture):** `repro3_falsifier_interface_escape.hy` (`fmt.Println(v)` boxing to `any` + returning capturing closure) triggers **3 real Go heap escapes** (`moved to heap: captured`, `func literal escapes to heap`, `v escapes to heap`), matching `Theorem FalsifierF4EscapesRejected`.
  - **Remedy Path:** Restrict `@noalloc` functions to monomorphic concrete types, non-capturing function values, and non-escaping borrows, backed by CI `-gcflags="-m"` regression checks on `@noalloc` packages.

## 4. Proposed `GUARANTEES.md` Text Delta (Not Applied in Spike PR)

**Before (Current non-guarantee):**
> Heap-freedom is not guaranteed by Tier-0; Go's escape analysis decides stack vs heap placement.

**After (If Adopted):**
> Functions annotated `@noalloc` are statically restricted to non-escaping borrows, fixed-size stack values, and monomorphic calls (rejecting interface boxing, escaping closures, and returned stack addresses), certified by CI `go build -gcflags="-m"` zero-escape checks.
