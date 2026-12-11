# W-4739 — The Expressiveness Census: Results & Methodology

**Issue:** [#4739](https://github.com/limitlessprojects/Go-Hybrid/issues/4739) (`[wildcard] The expressiveness census: port real Go programs to .hy and count what Tier-0 forces you to rewrite`)
**Compiler Baseline:** `942ddd6a` (`main` HEAD, `hyb` release build; originally authored on `af9d985` and rebased/re-verified with identical results)
**Toolchain Pins:** `go1.26.9` (`linux/arm64`) + `rustc 1.99.0`
**Regenerator Script:** [`tools/census.sh`](../../tools/census.sh) (delegating to [`tools/census_generate.py`](../../tools/census_generate.py))

---

## 1. Pre-Registered Decision Rule Verdict

| Metric | Measured Value | Threshold |
|---|---:|---|
| **Median `managed` blocks per 100 ported lines** | **0.00** | `>= 2.0` triggers heavy-tax; `<= 0.5` required for validation |
| **Median Tier-0 rewrite tax** (`naive.hy` → `accepted.hy`, `(add+del+mod)/naive_lines`) | **37.3%** | **`>= 25%` ⇒ Tier-0 shape unjustifiable; prioritize W-011** |
| **Median cross-language rewrite tax** (`original.go` → `accepted.hy`) | **115.6%** | Cross-language Go-vs-`.hy` syntax + Tier-0 combined churn |
| **Verdict (pre-registered rule)** | **`TIER0_HEAVY_TAX_PRIORITIZE_W011`** | Exceeds the `>= 25%` rewrite-tax threshold |

Even when engineers avoid `managed` escape hatches by rewriting programs into Tier-0-native actors, channels, and `move` transfers (8 of 9 programs achieved `0` `managed` blocks), the median intra-Hybrid Tier-0 rewrite tax from a direct transliteration (`naive.hy`) to an accepted port (`accepted.hy`) is **37.3%** (and **115.6%** vs. original Go).

---

## 2. Full 9-Program Census Table (`examples/census/`)

Generated mechanically by `tools/census.sh` into [`examples/census/census.tsv`](../../examples/census/census.tsv) and [`census.tsv`](census.tsv):

| Program | Orig Go | Naive `.hy` | Accepted `.hy` | Naive Tier-0 Rejects | Tier-0 Tax (`naive→acc`) | Cross Tax (`orig→acc`) | `managed` (per 100L) | Go-API Escapes | `-race` Tests (`go` / `hyb`) | Verdict |
|---|---:|---:|---:|---|---:|---:|---:|---:|---|---|
| `01-errgroup-fanout` | 92 | 89 | 82 | `HYB-E3001`×2, `HYB-E4001`×1 | 46.1% | 133.7% | 0 (`0.00`) | 0 | PASS / PASS | `REDESIGN` |
| `02-singleflight` | 149 | 145 | 197 | `HYB-E3001`×10, `HYB-E3103`×2 | 78.6% | 154.4% | 0 (`0.00`) | 0 | PASS / PASS | `REDESIGN` |
| `03-sync-once-dialer` | 71 | 65 | 81 | `HYB-E3001`×1, `HYB-E3013`×1 | 52.3% | 138.0% | 0 (`0.00`) | 0 | PASS / PASS | `REDESIGN` |
| `04-fan-in` | 71 | 60 | 61 | `HYB-E3001`×2 | 18.3% | 83.1% | 0 (`0.00`) | 0 | PASS / PASS | `REDESIGN` |
| `05-worker-pool` | 63 | 61 | 65 | `HYB-E3001`×2 | 18.0% | 57.1% | 2 (`3.08`) | 0 | PASS / PASS | `ESCAPED` |
| `06-select-timeout` | 49 | 42 | 46 | `HYB-E3001`×1 | 14.3% | 67.3% | 0 (`0.00`) | 0 | PASS / PASS | `REDESIGN` |
| `07-context-pipeline` | 90 | 88 | 92 | `HYB-E1001`×3, `HYB-E3001`×3, `HYB-E3005`×3 | 110.2% | 115.6% | 0 (`0.00`) | 0 | PASS / PASS | `REDESIGN` |
| `08-parallel-mapreduce` | 99 | 95 | 100 | `HYB-E3001`×3 | 18.9% | 94.9% | 0 (`0.00`) | 0 | PASS / PASS | `REDESIGN` |
| `09-semaphore` | 65 | 59 | 68 | `HYB-E3001`×2 | 37.3% | 129.2% | 0 (`0.00`) | 0 | PASS / PASS | `REDESIGN` |

Every edit from `naive.hy` → `accepted.hy` is revert-tested in each program's `REVERT_LOG.md` (with frozen `naive.hy` SHA-256 checksums and saved `checker-naive.*` / `checker-accepted.*` artifacts).

---

## 3. Diagnostic Histograms

### A. Naive `.hy` Tier-0 Reject Histogram (9 Programs)
- `HYB-E3001` (non-sendable value across `task` spawn: `&wg`, `&g`, `&d`, slices, closures): **26**
- `HYB-E1001` (uncurated Go stdlib `context` package): **3**
- `HYB-E3005` (fail-closed unresolvable channel `ctx.done()`): **3**
- `HYB-E3103` (stored borrow `*call` in `map[string]*call` struct field, rule `O12`): **2**
- `HYB-E3013` (foreign-call captured-write closure in `sync.once.do(...)`, rule `A5`): **1**
- `HYB-E4001` (`nil` returned for `[]string` slice, rule `N1`): **1**

### B. Untranslated Go Reject Sweep (54 Real `.go` Files)
Running `hyb check --json` directly on **54 unmodified `.go` files** (9 `examples/census/*/original.go` baselines + 45 Go 1.26.9 stdlib files across `sync`, `sync/atomic`, `context`, `io`, `net/http`, `time` — recorded in [`reject_sweep.tsv`](reject_sweep.tsv)):
- `HYB-E0001` (`identifier-case`, LX2 snake_case gate): **13,144**
- `HYB-E0002` (syntax/parser gate on `package` / `func` / `go` keywords): **11**
- **Tier-0 checks reached on raw `.go`:** **0 / 54** (all halted at lexer/parser before Tier-0 sendability analysis, reinforcing the W-011 `.hy`/`.go` split finding).

---

## 4. Independent Second-Porter Replication (`03-sync-once-dialer`)

Recorded in [`replication-03/REPLICATION.md`](replication-03/REPLICATION.md):
- **Replicator naive rejects:** `HYB-E3013` (`d.once.do(...)`) + `HYB-E3001` (`&d` across `task`) — identical diagnostic set.
- **Verdict comparison:** `REDESIGN` == `REDESIGN` (**zero verdict spread**).
- **Line-count spread:** `74` lines vs `81` lines (**8.64%** spread, well below the `< 20%` falsifier threshold).
- **Runtime verification:** `hyb build --race` passes and matches `expected.txt` verbatim.

---

## 5. Limitations (Stated Plainly)
1. **Self-contained stdlib baselines:** Because `hyb build` only compiles curated Go stdlib packages (not external `golang.org/x/sync` modules), `01-errgroup-fanout`, `02-singleflight`, and `09-semaphore` implement self-contained Go baselines (`sync.WaitGroup`/`sync.Mutex`/channels) in `original.go`.
2. **Scope:** Covers Tier-0 rows 1–3 (`task` spawn, channel sends, composites) + `A5`/`O12`/`N1` diagnostics encountered along the way; does not exercise the Rust-crate FFI boundary (`runtime/rust/hyrt`).
3. **Host platform:** Verified on `linux/arm64` (`go1.26.9`, `rustc 1.99.0`).
