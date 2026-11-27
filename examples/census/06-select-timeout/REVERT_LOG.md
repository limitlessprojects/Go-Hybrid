# Census Program #6 (`06-select-timeout`) — Revert Log

- **Issue**: Go-Hybrid Issue #4739
- **Verdict**: `REDESIGN`
- **Frozen `naive.hy` SHA-256**: `2d85361c994f429c384c638f5299904f77b9fa4b3ca261c127cb1bfa3c270aed`
- **Accepted `accepted.hy` SHA-256**: `071e21161b925ad57baeb1126b2c609b3143a789a2ee5825415e88adf8ae8e64`
- **`managed` count**: `0` block(s) (`0` of `2` spawn/send sites resolved via `managed`, `0.0%`)
- **Go-API escape count**: `0`

## `HYB-E` Diagnostics Encountered on `naive.hy`

1. `HYB-E3001` (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:32:2`:
   - `task producer(delays, ch)`
   - Message: `` `delays` ([]int) is not sendable across tasks ``
   - Note: `this slice is shared across tasks: mutable shared state must cross a boundary the checker can see (Tier-0 rule O4)`

*(Note during minimal-edit exploration: changing `task producer(delays, ch)` to `task producer(move delays, ch)` without copying `delays` into a fresh local triggered `HYB-E3004` (`move-on-gc-field`, Tier-0 rule `A1b` / `O5.1` / `O5.4`) because `delays` is a function parameter whose underlying storage may be retained/aliased by callers. Using `make([]int, len(delays))` + `copy(owned_delays, delays)` also preserved `delays` provenance and triggered `HYB-E3004` on `move owned_delays`. Building `owned_delays` as a fresh local slice via `append` of `int` elements satisfied exclusive local ownership.)*

## Surgical Edits (`naive.hy` -> `accepted.hy`) & Revert-Test Proofs

### Edit 1: Copy `delays` into an exclusively owned local slice `owned_delays` and transfer via `move owned_delays`
- **Where**: `run_scenario` (`naive.hy:30-34` -> `accepted.hy:30-38`).
- **Change**: Replaced direct slice spawn argument `task producer(delays, ch)` with:
  ```hy
  var owned_delays []int
  for _, d in delays {
      owned_delays = append(owned_delays, d)
  }
  ch := make(chan int, len(owned_delays))
  task producer(move owned_delays, ch)
  ```
- **Answers**: `HYB-E3001` at `naive.hy:32:2` (and avoids `HYB-E3004` on parameter `move`).
- **Revert test 1** (`/tmp/census_06_revert_test/revert_no_copy.hy`, removed after test):
  Reverting the fresh `owned_delays` local copy while keeping `move` (`task producer(move delays, ch)`) causes `hyb check --report-managed` to fail (exit `1`) with:
  ```text
  error[HYB-E3004]: cannot move `delays` ([]int) — `move` requires an exclusively owned local binding, not parameter `delays` (the caller retains the argument across intra-task calls) (O5.1 / O5.4)
    --> /tmp/census_06_revert_test/revert_no_copy.hy:32:16
  ```
- **Revert test 2** (`/tmp/census_06_revert_test/revert_no_move.hy`, removed after test):
  Keeping the fresh `owned_delays` copy while reverting `move` (`task producer(owned_delays, ch)`) causes `hyb check --report-managed` to fail (exit `1`) with:
  ```text
  error[HYB-E3001]: `owned_delays` ([]int) is not sendable across tasks
    --> /tmp/census_06_revert_test/revert_no_move.hy:36:2
  ```

## Constructs Deleted & Reason

- Direct cross-task sharing of parameter slice `delays` at `task producer(delays, ch)`.
- **Reason**: Tier-0 rule `A1c` (`O4`) rejects sending/sharing a mutable `[]int` slice across `task` boundaries without ownership transfer, and `A1b` (`O5.1` / `O5.4`) forbids `move` directly on a parameter binding (`delays`) because the caller retains its reference. Copying the scalar `int` elements into a fresh local `owned_delays` and transferring it via `move owned_delays` keeps all `select` + `time.after` producer/consumer logic unchanged with `0` `managed` blocks and `0` Go-API escapes.

## Verification Results

- `go test -race -v .`: `PASS` (`TestSelectTimeoutHappyPath`, `TestSelectTimeoutStalledProducer`, `TestSelectTimeoutImmediateStall`, `ok census/select_timeout 1.630s`)
- `hyb check --report-managed naive.hy`: exit `1` (`1` `HYB-E3001` error; `0` managed blocks, `0 of 2` spawn/send sites resolved via `managed`)
- `hyb check --report-managed accepted.hy`: exit `0` (`accepted.hy: OK (0 diagnostics)`, `managed: 0 block(s), 0 of 2 spawn/send sites resolved via managed (0.0%)`)
- `hyb build --race accepted.hy -o /tmp/census_06 && diff -u expected.txt <(/tmp/census_06)`: exit `0` (empty diff; exact match with `go run -race original.go`)
