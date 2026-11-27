# Census Program #7 (`07-context-pipeline`) — Revert Log

- **Issue:** Go-Hybrid Issue #4739 (`07-context-pipeline`: Go blog three-stage cancelled pipeline `gen -> sq -> filterEven`)
- **Directory:** `examples/census/07-context-pipeline/`
- **Frozen `naive.hy` SHA-256:** `e09b18b757a5c95b14588b8c0a57843216df2d4805936717c67952f179d85e37`
- **Accepted `accepted.hy` SHA-256:** `83e4a1c2e5dcb8dd19279d24af577bab6ab7d88c4548b225b250e1f0e9fbbc51`
- **Verdict:** `REDESIGN`
- **`managed` count:** `0` block(s) (`0` of `7` spawn/send sites resolved via `managed`, `0.0%`)
- **Go-API escape count:** `0` (`0` `HYB-E3013` sites)

---

## 1. `HYB-E` Diagnostics Encountered

### On `naive.hy` (`hyb check --report-managed naive.hy`, exit `1`, 9 errors)

1. **`HYB-E1001`** (`unresolved-name`) at `naive.hy:3:1`:
   - `import "context" is outside the M5 curated package allowlist`
2. **`HYB-E3001`** (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:10:2`:
   - `` `fn(...) {...}` (closure) is not sendable across tasks `` (`gen`)
3. **`HYB-E3005`** (`unproven-at-boundary`, Tier-0 rule `FC`) at `naive.hy:17:7`:
   - `` cannot prove `ctx.done(...)` is a channel — a receive source must resolve to `chan T` (O4.9) `` (`gen`)
4. **`HYB-E3001`** (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:28:2`:
   - `` `fn(...) {...}` (closure) is not sendable across tasks `` (`sq`)
5. **`HYB-E3005`** (`unproven-at-boundary`, Tier-0 rule `FC`) at `naive.hy:34:7`:
   - `` cannot prove `ctx.done(...)` is a channel — a receive source must resolve to `chan T` (O4.9) `` (`sq`)
6. **`HYB-E3001`** (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:45:2`:
   - `` `fn(...) {...}` (closure) is not sendable across tasks `` (`filter_even`)
7. **`HYB-E3005`** (`unproven-at-boundary`, Tier-0 rule `FC`) at `naive.hy:54:7`:
   - `` cannot prove `ctx.done(...)` is a channel — a receive source must resolve to `chan T` (O4.9) `` (`filter_even`)
8. **`HYB-E1001`** (`unresolved-name`) at `naive.hy:63:17`:
   - `` `context.with_cancel` cannot be resolved — package `context` is outside the M5 curated allowlist ``
9. **`HYB-E1001`** (`unresolved-name`) at `naive.hy:63:37`:
   - `` `context.background` cannot be resolved — package `context` is outside the M5 curated allowlist ``

### Intermediate Diagnostics Surfaced During Porting

- **`HYB-E3001`** (`not-sendable-spawn`, Tier-0 rule `O4`) on `ctx context.context`:
  - Once inline closures are extracted into named top-level tasks while keeping `ctx context.context`, `task run_gen(ctx, ...)` / `task run_sq(ctx, ...)` / `task run_filter_even(ctx, ...)` reject with: `` `ctx` (context.context) is not sendable across tasks ``.
- **`HYB-E3001`** (`not-sendable-spawn`, Tier-0 rule `O4`) on `wg *sync.wait_group`:
  - Once inline closures are extracted into named top-level tasks while keeping `wg *sync.wait_group`, `task run_gen(..., wg)` / `task run_sq(..., wg)` / `task run_filter_even(..., wg)` reject with: `` `wg` (*sync.wait_group) is not sendable across tasks ``.
- **`HYB-E1002`** (`unbuildable-declaration`, Tier-0 rule `BUILDABLE`) on unused `import "sync"`:
  - After replacing `sync.wait_group` with a native exit-signal channel, leaving `import "sync"` fails with: `` import `sync` is never used — the emitted Go carries it into the header and Go refuses `imported and not used` (HYB-E1002) ``.

---

## 2. Surgical Edits (`naive.hy` -> `accepted.hy`) & Revert-Test Proofs

All four edits were independently reverted in `/tmp/census_07_revert_test/` (removed after verification) and checked with `$HYB check --report-managed`:

### Edit 1: Replace `context.Context` cancellation with native broadcast channel `done chan bool`
- **Where:** `naive.hy:3,7,17,25,34,42,54,63,79` -> `accepted.hy:10-90`
- **Change:** Removed `import "context"`, replaced `ctx, cancel := context.with_cancel(context.background())` and `defer cancel()` / `cancel()` with `done := make(chan bool)` and `close(done)`, changed stage parameters from `ctx context.context` to `done <-chan bool`, and changed `<-ctx.done()` in all three `select` blocks to `<-done`.
- **Answers:** `HYB-E1001` (`import "context"`, `context.with_cancel`, `context.background`), `HYB-E3005` (`ctx.done(...)` not proven `chan T`, 3x), and intermediate `HYB-E3001` (`ctx` not sendable across tasks, 3x).
- **Revert-test proof** (`/tmp/census_07_revert_test/revert_edit1.hy`):
  Reverting `done chan bool` back to `import "context"`, `ctx context.context`, `<-ctx.done()`, and `context.with_cancel(context.background())` on `accepted.hy` causes `hyb check --report-managed` to exit `1` with 9 errors:
  - `HYB-E1001` at `3:1` (`import "context"`), `67:17` (`context.with_cancel`), `67:37` (`context.background`)
  - `HYB-E3005` at `17:6`, `34:6`, `54:6` (`cannot prove ctx.done(...) is a channel`)
  - `HYB-E3001` at `25:2`, `42:2`, `62:2` (`` `ctx` (context.context) is not sendable across tasks ``)

### Edit 2: Extract inline `task fn() { ... }()` closures into named top-level `fn` tasks
- **Where:** `naive.hy:10-21,28-38,45-58` -> `accepted.hy:10-67`
- **Change:** Replaced the three inline `task fn() { ... }()` spawns inside `gen`, `sq`, and `filter_even` with named top-level task functions `run_gen`, `run_sq`, and `run_filter_even` receiving explicit channel/value parameters (`done`, `in`/`start`/`count`, `out`, `exited`).
- **Answers:** `HYB-E3001` at `naive.hy:10:2`, `28:2`, `45:2` (`` `fn(...) {...}` (closure) is not sendable across tasks ``).
- **Revert-test proof** (`/tmp/census_07_revert_test/revert_edit2.hy`):
  Reverting `task run_gen(...)`, `task run_sq(...)`, `task run_filter_even(...)` back to inline `task fn() { ... }()` closures while keeping `done` and `exited` channels causes `hyb check --report-managed` to exit `1` with 3 errors:
  - `HYB-E3001` at `12:2`, `28:2`, `43:2` (`` `fn(...) {...}` (closure) is not sendable across tasks ``)

### Edit 3: Replace `sync.wait_group` / `&wg` with buffered completion channel `exited := make(chan bool, 3)`
- **Where:** `naive.hy:7-60,66-80` -> `accepted.hy:5-85`
- **Change:** Added helper `finish_stage(out chan<- int, exited chan<- bool)` (`close(out); exited <- true`), replaced `wg *sync.wait_group` / `wg.add(1)` / `defer wg.done()` / `wg.wait()` with `exited := make(chan bool, 3)`, `defer finish_stage(out, exited)` in each stage, and `for _ in 0..3 { <-exited }` in `run_pipeline`.
- **Answers:** Intermediate `HYB-E3001` on `wg *sync.wait_group` across `task` spawns.
- **Revert-test proof** (`/tmp/census_07_revert_test/revert_edit3.hy`):
  Reverting `exited` back to `import "sync"`, `var wg sync.wait_group`, `wg.add(1)`, `defer wg.done()`, `wg.wait()`, and `wg *sync.wait_group` parameter on `run_gen`/`run_sq`/`run_filter_even` causes `hyb check --report-managed` to exit `1` with 3 errors:
  - `HYB-E3001` at `22:2`, `41:2`, `63:2` (`` `wg` (*sync.wait_group) is not sendable across tasks ``)

### Edit 4: Remove unused `import "sync"`
- **Where:** `naive.hy:5` -> removed in `accepted.hy`
- **Change:** Dropped `import "sync"` once `sync.wait_group` was replaced by `exited`.
- **Answers:** `HYB-E1002` (unused import).
- **Revert-test proof** (`/tmp/census_07_revert_test/revert_edit4.hy`):
  Restoring `import "sync"` in `accepted.hy` causes `hyb check --report-managed` to exit `1` with:
  - `HYB-E1002` at `4:1` (`` import `sync` is never used ``)

---

## 3. Constructs Deleted & Reason

- **`import "context"`, `context.with_cancel(context.background())`, `ctx context.context`, `ctx.done()`:** Deleted because `context` is outside the M5 curated package allowlist (`HYB-E1001`), `context.context` is rejected as an unsendable foreign value across `task` boundaries (`HYB-E3001`, Tier-0 rule `O4`), and `ctx.done()` cannot be statically proven to return `chan T` (`HYB-E3005`, Tier-0 rule `FC`). Replaced with Go blog's native `done := make(chan bool)` broadcast-close pattern (`close(done)` + `<-done` in `select`), which preserves identical cancellation semantics in Tier-0 Hybrid.
- **Inline `task fn() { ... }()` closures:** Deleted because Tier-0 rule `A5`/`A1c` rejects spawned closures that capture their environment (`HYB-E3001`). Extracted into named top-level functions (`run_gen`, `run_sq`, `run_filter_even`) passing only sendable primitives and channels.
- **`import "sync"`, `var wg sync.wait_group`, `wg.add(1)`, `defer wg.done()`, `wg.wait()`, `&wg`:** Deleted because `*sync.wait_group` is a live borrow of mutable shared state and is not sendable across `task` boundaries (`HYB-E3001`, Tier-0 rule `O4`), and leaving `import "sync"` triggers `HYB-E1002`. Replaced with a buffered completion channel `exited := make(chan bool, 3)` drained 3 times after `close(done)`, preserving deterministic goroutine-exit synchronization with zero `managed` blocks.

---

## 4. Verification Results

- **`go test -race -v .`** (on `original.go` / `original_test.go`):
  - `TestContextPipelineBoundedPrefix`: `PASS` (`0.24s`)
  - `TestContextPipelineFullDrainAndZeroLimit`: `PASS` (`0.00s`)
  - `TestContextPipelineNoGoroutineLeak`: `PASS` (`0.07s`)
  - Overall: `PASS` (`ok census/context_pipeline 1.599s`)
- **`go run -race original.go > expected.txt`:**
  - `prefix: 5 [4 16 36 64 100]` (1 line)
- **`hyb check --report-managed naive.hy`:**
  - Exit `1` (`verdict: reject`, `9` errors: `3x HYB-E1001`, `3x HYB-E3001`, `3x HYB-E3005`; `0` warnings; `0` managed blocks, `0 of 6` sites)
- **`hyb check --report-managed accepted.hy`:**
  - Exit `0` (`verdict: accept`, `0` errors, `0` warnings; `managed: 0 block(s), 0 of 7 spawn/send sites resolved via managed (0.0%)`; `accepted.hy: OK (0 diagnostics)`)
- **`hyb build --race accepted.hy -o /tmp/census_07 && diff -u expected.txt <(/tmp/census_07)`:**
  - Built cleanly with `go1.26.9` (`--race`), ran `/tmp/census_07` -> `prefix: 5 [4 16 36 64 100]`, `diff` exited `0` (empty diff).
