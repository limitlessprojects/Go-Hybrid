# Census Program #4 (`04-fan-in`) — Revert Log

- **Issue**: Go-Hybrid Issue #4739
- **Verdict**: `REDESIGN`
- **Frozen `naive.hy` SHA-256**: `b15e907d2d031b3703eb5383aee51d484b0cfbcadbfcef87bd1144e85bd1797a`
- **`managed` count**: `0` block(s) (`0` of `6` spawn/send sites resolved via `managed`, `0.0%`)
- **Go-API escape count**: `0`

## `HYB-E` Diagnostics Encountered on `naive.hy`

1. `HYB-E3001` (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:36:9`:
   - `task forward(ch, out, &wg)`
   - Message: `` `&wg` (*sync.wait_group) is not sendable across tasks ``
   - Note: `` `&wg` lends the whole mutable foreign value — a live borrow of mutable shared state, which is not one of the sendable classes (O4) ``
2. `HYB-E3001` (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:38:5`:
   - `task close_when_done(&wg, out)`
   - Message: `` `&wg` (*sync.wait_group) is not sendable across tasks ``
   - Note: `` `&wg` lends the whole mutable foreign value — a live borrow of mutable shared state, which is not one of the sendable classes (O4) ``

## Surgical Edits (`naive.hy` -> `accepted.hy`) & Revert-Test Proofs

### Edit 1: Replace `&wg` in `forward` with a completion signal channel `done chan<- bool`
- **Where**: `forward` signature/body (`naive.hy:19-24` -> `accepted.hy:19-24`) and spawn site `task forward(ch, out, &wg)` (`naive.hy:36:9` -> `accepted.hy:37:9`).
- **Change**: Changed `wg *sync.wait_group` / `defer wg.done()` to `done chan<- bool` / `done <- true` after draining `ch`, and passed `done` instead of `&wg` at `task forward(ch, out, done)`.
- **Answers**: `HYB-E3001` at `naive.hy:36:9`.
- **Revert test** (`/tmp/census_04_revert_test/revert_forward.hy`, removed after test):
  Reverting only `forward` and its spawn site back to `wg *sync.wait_group` / `defer wg.done()` / `task forward(ch, out, &wg)` while keeping `close_when_done` on `done` causes `hyb check --report-managed` to fail (exit 1) with:
  ```text
  error[HYB-E3001]: `&wg` (*sync.wait_group) is not sendable across tasks
    --> /tmp/census_04_revert_test/revert_forward.hy:39:9
  ```

### Edit 2: Replace `&wg` in `close_when_done` and `fan_in` with counting join on `done <-chan bool`
- **Where**: `close_when_done` (`naive.hy:26-29` -> `accepted.hy:26-31`) and `fan_in` (`naive.hy:31-40` -> `accepted.hy:33-41`).
- **Change**: Replaced `var wg sync.wait_group` and `wg.add(len(inputs))` with `done := make(chan bool, len(inputs))`, changed `close_when_done(wg *sync.wait_group, out chan<- int)` (`wg.wait()`) to `close_when_done(done <-chan bool, count int, out chan<- int)` (`for _ in 0..count { <-done }`), and updated the spawn site to `task close_when_done(done, len(inputs), out)`.
- **Answers**: `HYB-E3001` at `naive.hy:38:5`.
- **Revert test** (`/tmp/census_04_revert_test/revert_closer.hy`, removed after test):
  Reverting only `close_when_done` and its spawn site back to `wg *sync.wait_group` / `wg.wait()` / `task close_when_done(&wg, out)` while keeping `forward` on `done` causes `hyb check --report-managed` to fail (exit 1) with:
  ```text
  error[HYB-E3001]: `&wg` (*sync.wait_group) is not sendable across tasks
    --> /tmp/census_04_revert_test/revert_closer.hy:38:5
  ```

## Constructs Deleted & Reason

- `var wg sync.wait_group`, `wg.add(len(inputs))`, `defer wg.done()`, `wg.wait()`, and `&wg` (`*sync.wait_group`) parameters/arguments at `task` spawn sites.
- **Reason**: Tier-0 rule `A1c` (`O4`) does not classify `&wg` (`*sync.wait_group`) as sendable across `task` boundaries because it is a live borrow of mutable foreign state. Replacing the `WaitGroup` synchronization counter with a buffered `done` channel (`chan bool`) achieves the exact same fan-in join semantics in Tier-0-native Hybrid without any `managed` escape hatch.

## Verification Results

- `go test -race -v .`: `PASS` (`TestFanInReceivesAllItems`, `TestFanInEmpty`, `ok census/fan_in 1.722s`)
- `hyb check --report-managed naive.hy`: exit `1` (`2` `HYB-E3001` errors; `0` managed blocks)
- `hyb check --report-managed accepted.hy`: exit `0` (`accepted.hy: OK (0 diagnostics)`, `managed: 0 block(s), 0 of 6 spawn/send sites resolved via managed (0.0%)`)
- `hyb build --race accepted.hy -o /tmp/census_04 && diff -u expected.txt <(/tmp/census_04)`: exit `0` (empty diff; exact match with `go run -race original.go`)
