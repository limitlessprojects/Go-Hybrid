# REVERT_LOG — `01-errgroup-fanout`

- **Issue**: Go-Hybrid #4739 (Census Program #1: `01-errgroup-fanout` — `golang.org/x/sync/errgroup` Parallel pattern)
- **Frozen `naive.hy` SHA-256**: `740f1eb25972612e9efd92ee5005107493bffbf0d3ad3b27d4c2323d804b3325`
- **Accepted `accepted.hy` SHA-256**: `9bb29d00366c1871b51249459e1f35de75f568226238c9f357138b2c2819f0ef`
- **Verdict**: `REDESIGN` (Tier-0 native buffered channel + `move` + value-typed result struct; `0` `managed` blocks, `0` Go-API escapes)

---

## 1. Diagnostics Encountered

### From `naive.hy` (`hyb check --report-managed naive.hy`)
1. **`HYB-E3001`** (`not-sendable-spawn`, line 54:9, Tier-0 rule `A1c`):
   - `` `&g` (*err_group) is not sendable across tasks ``
   - Reason: `g` is a mutable struct (`sync.wait_group`, `sync.mutex`, `err error`) shared across `task` spawns via `&g`; Tier 0 does not credit mutex synchronization at spawn sites.
2. **`HYB-E3001`** (`not-sendable-spawn`, line 54:9, Tier-0 rule `A1c`):
   - `` `results` ([]string) is not sendable across tasks ``
   - Reason: `results` is a mutable slice shared across `task` spawns (`results[idx] = val`).
3. **`HYB-E4001`** (`nil-for-non-nilable`, line 58:16, Tier-0 rule `N1`):
   - `` `nil` is not a valid value for a declared result of this function ([]string): []string has no nil (N1) ``
   - Reason: Hybrid slices do not have `nil`; error path must return `[]string{}`.

### Intermediate Diagnostics Encountered During Porting
4. **`HYB-E3002`** (`not-sendable-send`, Tier-0 rule `A1c`):
   - When storing `err error` directly inside `fetch_result` and sending `out <- move r`:
   - `` `r` (fetch_result) is not sendable at this channel send `` (`error` is treated as a foreign opaque value, so a struct holding `error` cannot be sent across tasks even with `move`).
5. **`HYB-E1002`** (`unbuildable-declaration`, Tier-0 rule `BUILDABLE`):
   - Leaving `import "sync"` after removing `err_group` (`sync.wait_group` / `sync.mutex`) triggers unused import error (`import `sync` is never used`).
   - Also observed during `hyb build` probing: calling `err.error()` passes `hy-check` (`foreign.rs` lowercase method list) but fails `go build` (`err.error undefined`); converting `err` via `fmt.sprint(err)` / `fmt.println(..., err)` compiles cleanly with `hyb build --race`.

---

## 2. Surgical Edits & Revert-Test Proofs

Every surgical edit from `naive.hy` to `accepted.hy` was verified by independently reverting it in `/tmp/revert_*.hy` and running `$HYB check --json --report-managed`:

| Edit | Change (`naive.hy` -> `accepted.hy`) | Diagnostic Answered | Revert-Test Proof (`/tmp` check) |
| :--- | :--- | :--- | :--- |
| **Edit 1** | Replace `return nil, err` with `return []string{}, first_err` in `run_parallel` | `HYB-E4001` | `/tmp/revert_1.hy` (`return nil, first_err`) -> returns `HYB-E4001` |
| **Edit 2** | Replace `&g` (`*err_group` with `sync.wait_group` + `sync.mutex` + `err`) across `task fetch_worker` with `ch := make(chan fetch_result, len(items))` and `out <- move r` | `HYB-E3001` (`&g`) | `/tmp/revert_2.hy` (restore `err_group` + `&g` at `task fetch_worker`) -> returns `HYB-E3001`: `` `&g` (*err_group) is not sendable across tasks `` |
| **Edit 3** | Remove shared `results []string` parameter from `fetch_worker`; write `results[r.idx] = r.val` exclusively on the owning goroutine after `r := <-ch` | `HYB-E3001` (`results`) | `/tmp/revert_3.hy` (pass `results` to `task fetch_worker`) -> returns `HYB-E3001`: `` `results` ([]string) is not sendable across tasks `` |
| **Edit 4** | Store `err_msg string` (via `fmt.sprint(err)`) in `fetch_result` instead of `err error`, reconstructing `errors.new(r.err_msg)` on the receiver | `HYB-E3002` | `/tmp/revert_4.hy` (store `err error` with `move err` inside `fetch_result`) -> returns `HYB-E3002`: `` `r` (fetch_result) is not sendable at this channel send `` |
| **Edit 5** | Remove unused `import "sync"` | `HYB-E1002` | `/tmp/revert_5.hy` (restore `import "sync"`) -> returns `HYB-E1002`: ``import `sync` is never used`` |

---

## 3. Constructs Deleted & Reason

- **`struct err_group` (`wg sync.wait_group`, `mu sync.mutex`, `err error`) and methods `set_error`, `wait`**: Deleted because Tier 0 rejects sharing a mutex-guarded mutable struct (`&g`) across `task` spawns (`HYB-E3001`, rule `A1c`). Replaced by a buffered Tier-0 channel `chan fetch_result` of capacity `len(items)`, which serves as both synchronization barrier (`len(items)` receives) and result/error transport.
- **`import "sync"`**: Deleted because removing `err_group` left `sync` unused (`HYB-E1002`).
- **Shared `results []string` task parameter**: Removed from `fetch_worker` signature (`HYB-E3001`, rule `A1c`); indexed slice assignment (`results[r.idx] = r.val`) now happens sequentially in `run_parallel` after receiving from `ch`.

---

## 4. Escape & Managed Counts

- **`managed` blocks**: `0` (`0 of 2 spawn/send sites resolved via managed (0.0%)`)
- **Go-API escapes**: `0`

---

## 5. Verification Results

- **`go test -race -v .`** (on `original.go` / `original_test.go`):
  - `TestRunParallelSuccess`: PASS
  - `TestRunParallelEmpty`: PASS
  - `TestRunParallelSingleError`: PASS
  - `TestRunParallelMultipleErrors`: PASS
  - `ok census/errgroup_fanout 1.187s`
- **`hyb check --report-managed naive.hy`**:
  - `verdict: reject`, `3` errors (`2x HYB-E3001`, `1x HYB-E4001`), `0` warnings, `0` managed blocks.
- **`hyb check --report-managed accepted.hy`**:
  - `verdict: accept`, `0` errors (`accepted.hy: OK (0 diagnostics)`), `0` warnings, `0` managed blocks (`0 of 2 spawn/send sites resolved via managed`).
- **`hyb build --race accepted.hy -o /tmp/census_01 && /tmp/census_01`**:
  - Built cleanly with `go1.26.9` (`--race` enabled).
  - `diff -u expected.txt <(/tmp/census_01)`: exit `0` (empty diff; exact 5-line match).
