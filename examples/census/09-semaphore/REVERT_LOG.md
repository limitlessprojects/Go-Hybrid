# Census Program #9 (`09-semaphore`) — Revert & Verification Log

- **Issue**: Go-Hybrid Issue #4739 (`09-semaphore`: channel-based bounded-parallelism semaphore limiting 12 tasks to `maxConc=3`, with atomic peak-concurrency verification and deterministic sorted results)
- **Directory**: `examples/census/09-semaphore/`
- **Frozen `naive.hy` SHA-256**: `14d8d1940404ef46caa434f74ee4a72192e95db955dc073892f012ac679805a1`
- **Accepted `accepted.hy` SHA-256**: `09d54b3d8309f2feb90c4af8cd2ebb976ecf2b3e9fe387ec0a30af90fd4ad180`
- **Verdict**: `REDESIGN`
- **`managed` count**: `0` block(s) (`0` of `3` spawn/send sites resolved via `managed`, `0.0%`)
- **Go-API escape count**: `0` (`0` `HYB-E3013` sites)

---

## 1. `HYB-E` Diagnostics Encountered

### From `naive.hy` (`hyb check --report-managed naive.hy`, exit `1`)
1. **`HYB-E3001`** (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:46:9`:
   - `task run_task(id, sem, &wg, &active, &peak, results)`
   - Message: `` `&wg` (*sync.wait_group) is not sendable across tasks ``
   - Note: `` `&wg` lends the whole mutable foreign value — a live borrow of mutable shared state, which is not one of the sendable classes (O4) ``
2. **`HYB-E3001`** (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:46:9`:
   - `task run_task(id, sem, &wg, &active, &peak, results)`
   - Message: `` `results` ([]int) is not sendable across tasks ``
   - Note: `` this slice is shared across tasks: mutable shared state must cross a boundary the checker can see (Tier-0 rule O4) ``

### Intermediate Diagnostic Encountered During Porting
3. **`HYB-E1002`** (`unbuildable-declaration`, Tier-0 rule `BUILDABLE`):
   - Leaving `import "sync"` after removing `sync.wait_group` causes ``import `sync` is never used — the emitted Go carries it into the header and Go refuses `imported and not used` (HYB-E1002)``.

Note: `sem` (`chan bool`, capacity `3`) and `&active` / `&peak` (`*atomic.int64`) passed Tier-0 checking cleanly with zero escapes.

---

## 2. Surgical Edits (`naive.hy` -> `accepted.hy`) & Revert-Test Proofs

Every surgical edit was verified by independently reverting it in `/tmp/census_09_revert_test/` and running `$HYB check --report-managed`:

### Edit 1: Replace `&wg` (`*sync.wait_group`) with channel-based join on `results_ch`
- **Where**: `run_task` (`naive.hy:22-36` -> `accepted.hy:25-41`) and `run_bounded` (`naive.hy:38-53` -> `accepted.hy:43-61`).
- **Change**: Removed `var wg sync.wait_group`, `wg.add(1)`, `wg.wait()`, and `wg *sync.wait_group` / `defer wg.done()`, and used `results_ch := make(chan task_result, total_tasks)` (`for _ in 0..total_tasks { r := <-results_ch; ... }`) as the completion barrier.
- **Answers**: `HYB-E3001` at `naive.hy:46:9` (`&wg`).
- **Revert-Test Proof** (`/tmp/census_09_revert_test/revert_wg.hy`, cleaned up after test):
  Restoring `import "sync"`, `var wg sync.wait_group`, `wg.add(1)`, `wg.wait()`, and `wg *sync.wait_group` (`&wg` at `task run_task`) while keeping `results_ch` and owning `results` caused `$HYB check --report-managed` to fail (exit `1`) with:
  ```text
  error[HYB-E3001]: `&wg` (*sync.wait_group) is not sendable across tasks
    --> /tmp/census_09_revert_test/revert_wg.hy:54:9
  ```

### Edit 2: Replace shared `results []int` slice writes with `task_result` channel sends (`move r`)
- **Where**: Added `struct task_result { id int; val int }` (`accepted.hy:9-12`), updated `run_task` (`accepted.hy:25-41`), and updated `run_bounded` (`accepted.hy:43-61`).
- **Change**: Removed `results []int` from `run_task` parameters and `task run_task(...)`; each task sends `r := task_result{id: id, val: val}; results_ch <- move r`, and `run_bounded` writes `results[r.id] = r.val` exclusively on the owning goroutine before `sort.ints(results)`.
- **Answers**: `HYB-E3001` at `naive.hy:46:9` (`results`).
- **Revert-Test Proof** (`/tmp/census_09_revert_test/revert_results.hy`, cleaned up after test):
  Restoring `results []int` on `run_task`, passing `results` into `task run_task(...)`, and writing `results[id] = val` inside `run_task` (without `&wg`) caused `$HYB check --report-managed` to fail (exit `1`) with:
  ```text
  error[HYB-E3001]: `results` ([]int) is not sendable across tasks
    --> /tmp/census_09_revert_test/revert_results.hy:52:9
  ```

### Edit 3: Remove unused `import "sync"`
- **Where**: Top imports (`naive.hy:3` -> removed in `accepted.hy`).
- **Change**: Dropped `import "sync"` once `sync.wait_group` was removed.
- **Answers**: `HYB-E1002`.
- **Revert-Test Proof** (`/tmp/census_09_revert_test/revert_import_sync.hy`, cleaned up after test):
  Restoring `import "sync"` at `accepted.hy:3` caused `$HYB check --report-managed` to fail (exit `1`) with:
  ```text
  error[HYB-E1002]: import `sync` is never used — the emitted Go carries it into the header and Go refuses `imported and not used` (HYB-E1002)
    --> /tmp/census_09_revert_test/revert_import_sync.hy:3:1
  ```

---

## 3. Constructs Deleted & Reason

- **`var wg sync.wait_group`, `wg.add(1)`, `defer wg.done()`, `wg.wait()`, and `&wg` (`*sync.wait_group`) parameter**: Deleted because Tier-0 rule `A1c` (`O4`) rejects passing `&wg` (a live borrow of mutable foreign state) across `task` boundaries (`HYB-E3001`). Receiving `total_tasks` messages from `results_ch` provides the exact same join barrier natively in Tier 0.
- **Shared `results []int` task parameter**: Deleted because Tier-0 rule `A1c` (`O4`) rejects sharing a mutable slice across tasks (`HYB-E3001`). Replaced with value-typed `task_result` structs sent via `results_ch <- move r` and indexed on the owning goroutine.
- **`import "sync"`**: Deleted because removing `sync.wait_group` left `sync` unused (`HYB-E1002`).
- **Preserved constructs**: Channel semaphore `sem := make(chan bool, limit)` (`sem <- true` / `<-sem`) and atomic concurrency tracking (`&active`, `&peak` `*atomic.int64` with `compare_and_swap` peak recording) are preserved intact.

---

## 4. Verification Results

- **`go test -race -v .`**:
  - `TestSemaphoreBoundedConcurrency`: `PASS` (`0.26s`)
  - `TestSemaphoreSingleSlotSerial`: `PASS` (`0.06s`)
  - `ok census/semaphore 1.382s` (0 race warnings)
- **`go run -race original.go > expected.txt`**:
  - `tasks=12 max_conc=3 within_limit=true`
  - `results: [1 12 23 34 41 52 63 74 81 92 103 114]`
- **`hyb check --report-managed naive.hy`**:
  - Exit `1`, `2` errors (`2x HYB-E3001`), `0` warnings, `0` managed blocks (`0 of 2 spawn/send sites`).
- **`hyb check --report-managed accepted.hy`**:
  - Exit `0` (`accepted.hy: OK (0 diagnostics)`), `managed: 0 block(s), 0 of 3 spawn/send sites resolved via managed (0.0%)`.
- **`hyb build --race accepted.hy -o /tmp/census_09` & `diff -u expected.txt <(/tmp/census_09)`**:
  - Built cleanly with `go1.26.9` (`--race` enabled).
  - `/tmp/census_09` exited `0` with 0 race warnings; `diff -u expected.txt <(/tmp/census_09)` produced empty diff (exit `0`).
  - Temporary `/tmp/census_09*` and `/tmp/census_09_revert_test` files removed after verification.
