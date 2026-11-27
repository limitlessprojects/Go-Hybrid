# Census Program #3 (`03-sync-once-dialer`) — Revert Log

## Verdict: `REDESIGN`

Zero `managed` blocks (`0` blocks, `0 of 6` spawn/send sites via `managed`) and zero Go-API closure-write escapes (`0` `HYB-E3013` sites). The naive Go-to-Hybrid transliteration (`sync.once` + double-checked `atomic.bool` on a shared `&dialer` borrow) failed two Tier-0 rules (`HYB-E3013` and `HYB-E3001`), and was ported via two surgical edits to a channel-mediated lazy-dialer actor (`dialer_actor` + `dial_req`) that is 100% Tier-0 verified and produces byte-exact output under `hyb build --race`.

## Baseline & Frozen Artifacts

- `original.go`: 71 lines (`package main`, lazy `Dialer` with double-checked `atomic.Bool` + `sync.Once` + `atomic.Int64` dial counter)
- `original_test.go`: 18 lines (`TestSingleInitialization` verifying `dial_count=1`, `requests_served=128`, `endpoint="tcp://127.0.0.1:9000"` across 10 iterations under `-race`)
- `naive.hy`: 65 lines, **frozen SHA-256**: `da9203029720ae0bb91fca460988c5cfd08c89d1724f55903a5f4c35a48cfde4`
- `accepted.hy`: 81 lines (`hyb check --report-managed` → `OK (0 diagnostics)`)

## Diagnostics Encountered on `naive.hy`

From `checker-naive.log` / `checker-naive.json`:

1. **`HYB-E3013` (`go-escape-captured-write`, Tier-0 rule `A5`)** at `naive.hy:22:5`:
   - `d.once.do(fn() { ... })`: closure writes the captured mutable binding `d` and is passed to foreign Go call `sync.once.Do`.
2. **`HYB-E3001` (`not-sendable-spawn`, Tier-0 rule `A1c`)** at `naive.hy:49:9`:
   - `task worker(w, reqs_per_worker, &d, results)`: `&d` (`*dialer`) is a live borrow of a mutable struct shared across tasks.

## Surgical Edits & Revert-Test Proofs

### Edit 1 — Remove `sync.once` foreign-closure escape (answers `HYB-E3013`)
- **Change**: Removed `import "sync"`, removed `once sync.once` from `struct dialer`, and replaced `d.once.do(fn() { ... })` in `fn (d *dialer) get_endpoint() string` with a direct single-owner guard `if !d.ready.load() { ... }`.
- **Constructs deleted & reason**: `sync.once` field and `d.once.do(fn() { ... })` call — `sync.once.Do` takes a Go callback closure that mutates captured `d`, triggering `HYB-E3013` (Tier-0 rule A5). Once `dialer` is owned exclusively by `dialer_actor`, single-task lazy initialization needs no `sync.once` synchronization.
- **Revert-test proof** (tested on `/tmp/revert_edit1.hy`): Reverting only Edit 1 on `accepted.hy` (restoring `import "sync"`, `once sync.once`, and `d.once.do(fn() { ... })` inside `get_endpoint()`) caused `$HYB check --report-managed` to fail with:
  - `error[HYB-E3013]: closure writes the captured binding \`d\` and is passed to a foreign Go call — the escape must be explicit (HYB-E3013)` at line 26 col 5.

### Edit 2 — Replace shared `&d` borrow with channel-mediated `dialer_actor` (answers `HYB-E3001`)
- **Change**: Added `struct dial_req { reply chan<- string }` and `fn dialer_actor(...)` which exclusively owns `d := dialer{target: target}`. In `run_dialer`, spawned `task dialer_actor("127.0.0.1:9000", dial_reqs, &dials, actor_done)` (`&dials` is `*atomic.int64`, class-2 sendable) and passed `dial_reqs` (`chan<- dial_req`) instead of `&d` to each `task worker(...)`. Workers request the endpoint via `dial_reqs <- dial_req{reply: reply}` and receive on `<-reply`.
- **Constructs deleted & reason**: Shared `*dialer` cross-task pointer borrow `&d` in `task worker(..., &d, results)` — Tier-0 rule A1c forbids sharing a mutable struct borrow across tasks (`HYB-E3001`) because `d.endpoint` and `d.ready` live in the same mutable struct. Channel-mediated actor ownership preserves lazy initialization (dial occurs only on the first worker request, once) with zero shared mutable struct state.
- **Revert-test proof** (tested on `/tmp/revert_edit2.hy`): Reverting only Edit 2 on `accepted.hy` (instantiating `d` in `run_dialer` and passing `&d` to `task worker(w, reqs_per_worker, &d, results)`) caused `$HYB check --report-managed` to fail with:
  - `error[HYB-E3001]: \`&d\` (*dialer) is not sendable across tasks` at line 44 col 9.

## Audit Metrics

- **`managed` blocks**: `0`
- **Spawn/send sites resolved via `managed`**: `0 of 6` (`0.0%`)
- **Go-API escape sites (`HYB-E3013`)**: `0` (in `accepted.hy`; `1` in `naive.hy`)

## Verification Results

- **`go test -race -v .`**:
  - `=== RUN   TestSingleInitialization`
  - `--- PASS: TestSingleInitialization (0.11s)`
  - `PASS` (`ok census/sync_once_dialer 1.176s`)
- **`go run -race original.go` (`expected.txt`)**:
  - `dial_count=1 requests_served=32 endpoint=tcp://127.0.0.1:9000`
- **`hyb check --report-managed accepted.hy`**:
  - `managed: 0 block(s), 0 of 6 spawn/send sites resolved via managed (0.0%)`
  - `accepted.hy: OK (0 diagnostics)`
- **`hyb build --race accepted.hy -o /tmp/census_03 && /tmp/census_03`**:
  - `dial_count=1 requests_served=32 endpoint=tcp://127.0.0.1:9000`
  - `diff -u expected.txt <(/tmp/census_03)` exited `0` (empty diff).
