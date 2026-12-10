# Wildcard #5619 Executable Spike — Post-Emit Go Verifier (`hyverify`)

Isolated, zero-dependency executable spike for Wildcard proposal **#5619** (*Kill syntactic AST whack-a-mole: verify A5 escape & constant-key aliasing directly on emitted Go*).

## Why This Exists (Empirical Motivation on `main` `8edb9107`)

We reproduced and patched four distinct syntactic soundness holes in `hy-check` on `main` (`8edb9107ab43`):
- **#5612** (PR #5614): `builtins::const_idx` compared raw integer token strings (`"1"` != `"0x1"`), bypassing `HYB-E3013` (`go run -race` data race).
- **#5613** (PR #5617): `builtins::closure_writes_captured` performed a single forward pass without loop back-edge replay, bypassing `HYB-E3013` (`go run -race` data race).
- **#5615** (PR #5618): `walk::lit_index_key` compared raw float token strings (`"1.0"` != `"1.00"` / `"1"` / `"0x1p0"`), bypassing O8 `HYB-E3102` (silent lost update).
- **#5616** (PR #5620): `freeze::check_loop_backedge` skipped `check_loop_backedge_replay` on `break`/`return`-terminated loops with `continue` when no move was present (`HYB-E3104` bypass).

This spike tests whether running a compact (~350 LOC), **zero-external-dependency** Go verifier built directly on Go's standard library (`go/parser`, `go/types`, `go/constant`, `go/importer`, `go/ast`) over emitted Go eliminates these classes by construction.

## Reproducibility

```bash
cd spikes/w5619-go-ssa-verifier
test -z "$(gofmt -l .)"
go vet ./...
go test -v -race ./...
```

## Pre-Registered Hypotheses & Measured Results (`go1.26.11 linux/amd64`)

| Hypothesis | Target | Measured Result | Verdict |
|---|---|---|---|
| **H1 (Soundness)** | Catch #5612 (map/slice/callee `0x1`), #5613 (1-hop & 2-hop loop rebind), and #5615 (`1.0`/`1.00`/`1`/`0x1p0`) with zero syntactic radix/float parsers | **7/7 subtests PASS** — `go/constant.ToInt` + `go/types` object identity + fixed-point loop walk caught every case | **PASS** |
| **H2 (Precision)** | 0 false positives on disjoint hex keys, disjoint hex slice indices, local-only loop aliases, `//hy:managed` directives, and disjoint float slots | **5/5 subtests PASS** (0 findings) | **PASS** |
| **H3 (Latency)** | Warm p50 verification overhead `< 150 ms` per file (falsifier: `> 500 ms`) | **`warm_p50 = 276.023 µs`** (`0.276 ms`), `warm_max = 337.535 µs` over 20 runs (`cold = 2.40 ms` for cached `time`); **honest caveat:** cold uncached stdlib `net/http` import under `-race` took **`9.17 s`** | **PASS (warm) / Narrowing Required (cold)** |
| **H4 (Dynamic-dispatch boundary — predicted falsifier)** | Fail-closed `StrictDynamic` mode on type-erased `any` / `interface{}` calls | **Falsifier FIRED as predicted:** `var erased any = runLocal; erased.(func(func()))(...)` emitted `HYB-E3013-DYN` on a purely synchronous local runner | **FALSIFIER CONFIRMED (M2 learning)** |

## Key Engineering Learnings (M2)

1. **`go/constant` kills literal-spelling whack-a-mole in ~15 LOC:** `1`, `0x1`, `0b1`, `0o1`, `01`, `1+0`, `'a'`, `1.0`, `1.00`, `1e0`, `0x1p0`, and `-0.0` all canonicalize identically via `go/types` + `constant.ToInt`, catching both #5612 and #5615 (including Go hex floats `0x1p0`) without writing a single custom parser.
2. **Warm latency is 540× under budget (`0.276 ms`), but cold stdlib import (`9.17 s` on `net/http` under `-race`) proves process-per-file invocation is a non-starter:** a production post-emit verifier must either share a persistent `types.Importer` cache (daemon / `gopls` / `hyb build` session) or run in CI / `hyb build` rather than spawning a cold Go binary on every editor save.
3. **H4 pins the exact soundness-vs-ergonomics wall:** once a callable crosses `interface{}`/`any`, neither AST heuristics nor `go/types`/`go/ssa` without whole-program pointer analysis can prove locality without false positives — requiring explicit `managed("...", "interop")` (or narrowing dynamic interface dispatch) at that exact boundary.
