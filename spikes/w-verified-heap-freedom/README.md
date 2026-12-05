# Spike: Machine-Checked Heap-Freedom & Zero-Escape Discipline (`@noalloc`)

**Target:** `MOONSHOT.md` Active Solicitation #4 (*"Impossible" guarantees — Heap-freedom proofs for the checked subset*).

## Sacred Cow Killed
`GUARANTEES.md` explicitly excludes heap-freedom from Tier-0 guarantees because Go's escape analysis is compiler-internal and implicit. This spike demonstrates that a lexical `@noalloc` zero-escape discipline can be:
1. **Formally proven heap-free** in **Dafny 4.11.0 + Z3 4.12.1** (`HeapFreedom.dfy`, `10 verified, 0 errors`, 0 warnings), proving `heapAllocs == 0` and lexical stack-frame dominance across any admitted trace.
2. **Empirically cross-checked against real `go build -gcflags="-m"`** (`go1.26.9`, `heap_freedom_check.py`) across 3 minimal `.hy` repros (`repros/`), proving `0` heap escapes on certified `@noalloc` code and showing our pre-registered **Falsifier F4** (`interface{}` boxing via `fmt.Println` + closure capture) firing cleanly with exact `escapes to heap` / `moved to heap` diagnostics.

## Artifacts (Strictly Scoped to `spikes/w-verified-heap-freedom/`)
- `HeapFreedom.dfy` — Machine-checked **Dafny 4.11.0 + Z3 4.12.1** proof (`10 verified, 0 errors`, 0 warnings).
- `heap_freedom_check.py` — Runs real `go build -gcflags="-m"` on lowered Go code for all 3 minimal repros in `repros/`.
- `repros/repro1_stack_only_noalloc.hy`, `repros/repro2_stack_scratch_loop.hy`, `repros/repro3_falsifier_interface_escape.hy`.
- `RESULTS.md` — Exact verifier outputs, falsifier analysis, and proposed before/after `GUARANTEES.md` text delta.

## Reproduce
```bash
dafny verify spikes/w-verified-heap-freedom/HeapFreedom.dfy
python3 spikes/w-verified-heap-freedom/heap_freedom_check.py
```
