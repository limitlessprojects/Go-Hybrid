# Census Program #5 (`05-worker-pool`) — Revert & Verification Log

- **Issue:** Go-Hybrid #4739 (`05-worker-pool`: worker pool with bounded channel and `sync.WaitGroup`)
- **Directory:** `examples/census/05-worker-pool/`
- **Frozen `naive.hy` SHA-256:** `72970b099e0a0c1ddf906047291b358336f02fea3c1ae5acb8547edc9a35f943`
- **Accepted `accepted.hy` SHA-256:** `831fabf0b202bdf6b53b8c6e9e4a4ea26dfd67e0f5e6fb61aea7a3f3b91ed366`
- **Verdict:** `ESCAPED`

---

## 1. Diagnostics Encountered

### `naive.hy` (`hyb check --report-managed naive.hy`, exit `1`)
- **`HYB-E3001`** (`not-sendable-spawn`, tier0 rule `A1c`) at `naive.hy:36:3`:
  - `` `&wg` (*sync.wait_group) is not sendable across tasks ``
  - Reason: `&wg` lends the whole mutable foreign value — a live borrow of mutable shared state (O4).
- **`HYB-E3001`** (`not-sendable-spawn`, tier0 rule `A1c`) at `naive.hy:39:2`:
  - `` `fn(...) {...}` (closure) is not sendable across tasks ``
  - Reason: spawned callee is a closure capturing its environment (`wg`, `results`) (A5).

### `accepted.hy` (`hyb check --report-managed accepted.hy`, exit `0`)
- `0` errors, `2` warnings:
  - **`HYB-E8001`** (`managed-share`, `MANAGED`) at `accepted.hy:37:4`: `` `&wg` (*sync.wait_group) shared across tasks (unchecked) ``
  - **`HYB-E8001`** (`managed-share`, `MANAGED`) at `accepted.hy:42:3`: `` `fn(...) {...}` (closure) shared across tasks (unchecked) ``

---

## 2. Surgical Edits & Revert-Test Proofs

### Edit 1 — Wrap worker spawn loop sharing `&wg` in `managed(..., "atomic")`
- **Location:** `accepted.hy:34-39` (diff from `naive.hy:34-37`)
- **Change:** Wrapped the `for i in 0..num_workers` loop calling `task worker(i, jobs, results, &wg)` in:
  ```hy
  managed("WaitGroup counter is internally synchronized across worker tasks", "atomic") {
      ...
  }
  ```
- **Answers:** `HYB-E3001` at `naive.hy:36:3` (`&wg` not sendable across tasks).
- **Revert-Test Proof (in `/tmp/revert_edit1.hy`):**
  Removed the `managed(..., "atomic") { ... }` wrapper around the worker loop while keeping Edit 2 intact, and ran `$HYB check --report-managed /tmp/revert_edit1.hy`.
  - **Result:** Exited `1` and immediately restored:
    `error[HYB-E3001]: '&wg' (*sync.wait_group) is not sendable across tasks` at line `36:3` (with `managed: 1 block(s), 1 of 4 spawn/send sites resolved via managed (25.0%)`).

### Edit 2 — Wrap closer closure task in `managed(..., "actor")`
- **Location:** `accepted.hy:41-46` (diff from `naive.hy:39-42`)
- **Change:** Wrapped the closer goroutine `task fn() { wg.wait(); close(results) }()` in:
  ```hy
  managed("closer task waits on WaitGroup and closes results after all workers exit", "actor") {
      ...
  }
  ```
- **Answers:** `HYB-E3001` at `naive.hy:39:2` (closure not sendable across tasks).
- **Revert-Test Proof (in `/tmp/revert_edit2.hy`):**
  Removed the `managed(..., "actor") { ... }` wrapper around the closer closure task while keeping Edit 1 intact, and ran `$HYB check --report-managed /tmp/revert_edit2.hy`.
  - **Result:** Exited `1` and immediately restored:
    `error[HYB-E3001]: 'fn(...) {...}' (closure) is not sendable across tasks` at line `41:2` (with `managed: 1 block(s), 1 of 4 spawn/send sites resolved via managed (25.0%)`).

---

## 3. Constructs Deleted

- **None (0 constructs deleted).** All constructs from `original.go` / `naive.hy` — bounded `jobs` channel (`cap=4`), `sync.wait_group`, `&wg` passed to `worker`, closer closure `task fn() { wg.wait(); close(results) }()`, and `sort.ints(got)` — are preserved.

---

## 4. Escape & Audit Metrics

- **`managed` block count:** `2` (`categories: atomic: 1, actor: 1`)
- **Spawn/send sites resolved via `managed`:** `2` of `4` (`50.0%`)
  - Covered by `managed`: `task worker(i, jobs, results, &wg)` (`&wg`), `task fn() { wg.wait(); close(results) }()` (closure).
  - Checked cleanly without `managed`: `results <- result{...}` (value struct), `jobs <- job{...}` (value struct).
- **Go-API escape count:** `0` (no foreign Go-API callback/handler escapes; `0` `HYB-E3013` sites).

---

## 5. Verification Results

- **`go test -race -v .`:**
  - `TestRunPoolDeterministic`: `PASS` (`0.07s`, total `ok census/worker_pool 1.218s`), 0 race warnings.
- **`go run -race original.go > expected.txt`:**
  - Output: `[2 2 4 6 8 10 12 18]` (1 line).
- **`hyb check --report-managed accepted.hy`:**
  - Exit `0` (`errors: 0`, `warnings: 2` `HYB-E8001`).
- **`hyb build --race accepted.hy -o /tmp/census_05` & `/tmp/census_05`:**
  - Built cleanly with Go `go1.26.9` (`-race`).
  - `/tmp/census_05` output: `[2 2 4 6 8 10 12 18]`, 0 race warnings.
  - `diff -u expected.txt <(/tmp/census_05)`: empty diff, exit `0`.
