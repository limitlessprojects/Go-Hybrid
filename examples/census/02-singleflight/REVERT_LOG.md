# Census Program #2 (`02-singleflight`) — Revert Log

## Verdict: `REDESIGN`

Zero `managed` blocks (`0` blocks, `0 of 18` spawn/send sites resolved via `managed`) and zero Go-API closure-write escapes (`0` `HYB-E3013` sites). The naive Go-to-Hybrid transliteration (`sync.mutex` + `map[string]*call` + waiter `chan bool` on a shared `&group` borrow) failed Tier-0 rules `HYB-E3103` (`O12` stored borrow) and `HYB-E3001` (`A1c` non-sendable mutable struct borrow). Redesigning to a channel-mediated singleflight coordinator actor (`coordinator` owning `in_flight` locally) additionally surfaced `HYB-E3002` (`O4`/`O4.6` opaque `error` cannot cross channels) and an MVP-0 emitter constraint (max 2 function return values). All four issues were resolved cleanly without `managed` via 4 surgical edits, and `hyb build --race` produces byte-exact output matching `go run -race original.go`.

## Baseline & Frozen Artifacts

- `go.mod`: 3 lines (`module census/singleflight`, `go 1.26.9`)
- `original.go`: 149 lines (`package main`, self-contained `singleflight.Group` with `sync.Mutex`, `map[string]*call`, waiter `chan bool`, panic-safe `defer recover()` cleanup, and deterministic concurrent + sequential + panic-recovery driver)
- `original_test.go`: 131 lines (`TestDoCoalescing`, `TestDoDistinctKeysAndReuse`, `TestDoPanicRecovery`)
- `expected.txt`: 5 lines (exact stdout of `go run -race original.go`)
- `naive.hy`: 145 lines, **frozen SHA-256**: `25548038e9a9c25297742849d93f9be1e2f12831732c05f9defda949dc5d03cd`
- `accepted.hy`: 197 lines (`hyb check --report-managed` → `OK (0 diagnostics)`, `hyb check --deny-managed` → `OK (0 diagnostics)`)

## Diagnostics Encountered

### On `naive.hy` (`checker-naive.log` / `checker-naive.json`) — 12 errors total

1. **`HYB-E3103` (`stored-borrow`, Tier-0 rule `O12`)** (2 diagnostics):
   - `naive.hy:14:8`: `struct field \`group.m\` has pointer type \`map[string]*call\` — fields never hold borrows`
   - `naive.hy:20:9`: `a borrow value cannot be stored in the field \`g.m\`` (`g.m = map[string]*call{}`)
2. **`HYB-E3001` (`not-sendable-spawn`, Tier-0 rule `A1c`)** (10 diagnostics):
   - `naive.hy:81:5`, `82:5`, `83:5`, `84:5`, `90:9`, `93:9`, `95:5`, `96:5`, `119:5`, `120:5`: `\`&g\` (*group) is not sendable across tasks` (Tier 0 does not credit `sync.mutex` at spawn sites).

### Intermediate Tier-0 & Emitter Constraints Surfaced During Actor Redesign

3. **`HYB-E3002` (`not-sendable-send`, Tier-0 rules `O4` / `O4.6`)**:
   - Passing Go's `error` interface inside `complete_req{...}` and `sf_result{...}` across channels fails with `error[HYB-E3002]: \`err\` (error) is not sendable at this channel send` because `error` is classified as `ForeignOpaque("error")`.
4. **Tier-0 struct-of-channels sendability (`HYB-E3001`)**:
   - Even when `struct group` contains only `chan` fields (`reqs`, `dones`), Tier 0 classifies `TypeShape::Struct` as mutable GC state and rejects passing `g` by value to `task run_caller(g, ...)`. Callers must receive raw channel arguments `g.reqs, g.dones`.
5. **MVP-0 emitter return-arity limit (`error [emit]`)**:
   - `hy-emit` currently rejects functions returning 3 values (`error [emit]: emitter (MVP-0): not yet supported: functions with 3 results (max 2: value + error)`), whereas `singleflight.Group.Do` returns `(string, error, bool)`.

## Surgical Edits & Revert-Test Proofs

### Edit 1 — Remove pointer-map stored borrow `map[string]*call` (answers `HYB-E3103`)
- **Change**: Deleted `struct call` and `m map[string]*call` from `struct group`; moved in-flight tracking into a task-local `in_flight := map[string][]chan<- sf_result{}` map owned exclusively by `fn coordinator`.
- **Constructs deleted & reason**: `struct call` and `group.m map[string]*call` — Tier-0 rule `O12` (`HYB-E3103`) forbids storing pointer types (`*call`) inside struct fields (`map[string]*call`). Storing per-waiter send-only result channels (`[]chan<- sf_result`) locally inside `coordinator` avoids pointer fields entirely.
- **Revert-test proof** (`/tmp/revert_edit1.hy`): Re-adding `struct call` and `m map[string]*call` to `struct group` and `new_group()` caused `$HYB check --report-managed` to fail with:
  - `error[HYB-E3103]: struct field \`group.m\` has pointer type \`map[string]*call\` — fields never hold borrows` at `34:11`.

### Edit 2 — Replace shared `&group` + `sync.mutex` with channel-mediated `coordinator` actor (answers `HYB-E3001`)
- **Change**: Removed `import "sync"` and `mu sync.mutex`; added `lookup_req`, `complete_req`, `coordinator(reqs, dones)`, and `new_group()`. `main` passes raw channels `g.reqs, g.dones` (`chan<- lookup_req`, `chan<- complete_req`) directly to each `task run_caller(g.reqs, g.dones, ...)` instead of `&g` (or `g` by struct value). The leader runs `work()` locally inside its own caller task (via `run_leader` with `defer` + `recover()`), never sending closures across channels.
- **Constructs deleted & reason**: `sync.mutex`, `do_call`, and `&g` (`*group`) cross-task borrow — Tier-0 rule `A1c` (`HYB-E3001`) does not credit `sync.mutex` at `task` spawns and forbids sharing mutable structs (or even structs wrapping only channels) across tasks. Channel-mediated actor ownership preserves single-flight coalescing, panic-safe cleanup, and post-completion reuse with zero shared mutable state.
- **Revert-test proof** (`/tmp/revert_edit2.hy`): Reverting `run_caller` to accept `g *group` and spawning `task run_caller(&g, ...)` caused `$HYB check --report-managed` to fail with:
  - `error[HYB-E3001]: \`&g\` (*group) is not sendable across tasks` at `132:5` (and all 10 spawn sites).

### Edit 3 — Serialize `error` across channels as `err_msg string` (answers `HYB-E3002`)
- **Change**: Replaced `err error` in `struct sf_result` and `struct complete_req` with `err_msg string`. `run_leader` formats non-nil errors via `fmt.sprintf("%v", err)` (or `"singleflight: panic recovered"` on panic) before sending to `dones`, and `sf_do` reconstructs `errors.new(res.err_msg)` when `res.err_msg != ""`.
- **Constructs deleted & reason**: Direct `error` field inside channel message structs — Tier-0 rule `O4`/`O4.6` (`HYB-E3002`) treats `error` as an opaque foreign type (`ForeignOpaque("error")`) that cannot cross channel send boundaries.
- **Revert-test proof** (`/tmp/revert_edit3.hy`): Restoring `err error` in `sf_result` and `complete_req` caused `$HYB check --report-managed` to fail with:
  - `error[HYB-E3002]: \`d.err\` (error) is not sendable at this channel send` at `52:21` and `error[HYB-E3002]: \`err\` (error) is not sendable at this channel send` at `86:9`.

### Edit 4 — Pack `(val, shared)` into `sf_output` so `sf_do` returns 2 results (answers MVP-0 emitter limit)
- **Change**: Added `struct sf_output { val string; shared bool }` and changed `sf_do` from `(string, error, bool)` to `(sf_output, error)`.
- **Constructs deleted & reason**: 3-value function return signature `(string, error, bool)` — `hyb check` accepts it, but MVP-0 `hy-emit` rejects functions with more than 2 return values (`max 2: value + error`).
- **Revert-test proof** (`/tmp/revert_edit4.hy`): Reverting `sf_do` back to `(string, error, bool)` caused `$HYB build --race` to fail with:
  - `error [emit]: emitter (MVP-0): not yet supported: functions with 3 results (max 2: value + error)`.

## Audit Metrics

- **`managed` blocks**: `0`
- **Spawn/send sites resolved via `managed`**: `0 of 18` (`0.0%`)
- **Go-API escape sites (`HYB-E3013`)**: `0` (in both `naive.hy` and `accepted.hy`)

## Verification Results

- **`go test -race -v .`**:
  - `=== RUN   TestDoCoalescing` — `PASS`
  - `=== RUN   TestDoDistinctKeysAndReuse` — `PASS`
  - `=== RUN   TestDoPanicRecovery` — `PASS`
  - `ok census/singleflight 1.541s`
- **`go run -race original.go` (`expected.txt`)**:
  ```
  key=alpha callers=5 execs=2 shared=4 errs=0 val=alpha#2
  key=beta callers=3 execs=1 shared=3 errs=0 val=beta#1
  key=boom callers=3 execs=2 shared=2 errs=2 val=boom#2
  key=gamma callers=2 execs=1 shared=2 errs=0 val=gamma#1
  total callers=13 execs=6
  ```
- **`hyb check --report-managed accepted.hy`**:
  - `managed: 0 block(s), 0 of 18 spawn/send sites resolved via managed (0.0%)`
  - `accepted.hy: OK (0 diagnostics)`
- **`hyb check --deny-managed accepted.hy`**:
  - `accepted.hy: OK (0 diagnostics)`
- **`hyb build --race accepted.hy -o /tmp/census_02 && /tmp/census_02`**:
  - Built cleanly (`go1.26.9`) and `diff -u expected.txt <(/tmp/census_02)` exited `0` (empty diff).
