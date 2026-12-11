# Revert & Audit Log — `08-parallel-mapreduce`

## Baseline & Frozen Naive Port
- **Original Go**: `original.go` (99 lines) + `original_test.go` (52 lines)
- **Go Race Test**: `go test -race -v .` → PASS (`TestMapReduceWordFrequencies`, `TestMapReduceEmptyAndSingleLine`, `TestFormatCountsSorted`)
- **Frozen `naive.hy`** (95 lines):
  - SHA-256: `460cd33c5d16899a312f031b53b43f035eddf212c29c3249517c59c49a8883feda`
- **`accepted.hy`** (100 lines):
  - SHA-256: `48d05c0755ab371d5b6c3c887d602a16eb46aa51ec0a33b81598c546a5608144`

## Checker Diagnostics on `naive.hy`
`hyb check --report-managed naive.hy` exited `1` with **3 errors**, `0` warnings (`managed: 0 block(s), 0 of 1 spawn/send sites resolved via managed`):
1. `HYB-E3001` (`naive.hy:56:9`, rule `O4`/`A1c`): `` `shard` ([]string) is not sendable across tasks `` (sub-slice view of `lines`).
2. `HYB-E3001` (`naive.hy:56:9`, rule `O4`/`A1c`): `` `partials` ([]map[string]int) is not sendable across tasks `` (shared output slice indexed by worker ID).
3. `HYB-E3001` (`naive.hy:56:9`, rule `O4`/`A1c`): `` `&wg` (*sync.wait_group) is not sendable across tasks ``.

## Surgical Edits & Revert-Test Verification
1. **Edit 1 (`HYB-E3001` on `shard`)**: Replaced shared sub-slice `shard := lines[start:end]` with a freshly allocated copy (`shard := make([]string, end-start)`) passed via `move shard`.
   - *Revert test (sub-slice without copy/move)*: `hyb check` exited `1` with ``error[HYB-E3001]: `shard` ([]string) is not sendable across tasks``.
   - *Revert test (drop `move` on fresh `shard`)*: `hyb check` exited `1` with ``error[HYB-E3001]: `shard` ([]string) is not sendable across tasks``.
2. **Edit 2 (`HYB-E3001` on `partials` & `&wg`)**: Replaced shared `partials []map[string]int` and `sync.wait_group` (`&wg`) with `out := make(chan map[string]int, workers)`, `out <- move local` in `map_worker`, and single-owner `for i in 0..launched { partials[i] = <-out }` collection.
   - *Revert test (restore `partials` slice parameter)*: `hyb check` exited `1` with ``error[HYB-E3001]: `partials` ([]map[string]int) is not sendable across tasks``.
3. **Edit 3 (`HYB-E1002` unused import)**: Removed `import "sync"` after eliminating `sync.wait_group`.
   - *Revert test (restore `import "sync"`)*: `hyb check` exited `1` with ``error[HYB-E1002]: import `sync` is never used``.

## Metrics & Verdict
- **Constructs deleted outright**: `sync.WaitGroup` (`wg.Add`, `wg.Done`, `wg.Wait`) — replaced by counted channel fan-in.
- **`managed` blocks**: `0` (`0` of `2` spawn/send sites resolved via `managed`, `0.0%`).
- **Go-API escapes**: `0`.
- **Checker accepted**: `hyb check --report-managed accepted.hy` → exit `0` (`OK (0 diagnostics)`).
- **Runtime & Race**: `hyb build --race accepted.hy -o /tmp/census_08 && diff -u expected.txt <(/tmp/census_08)` → exit `0` (exact match, 0 races).
- **Verdict**: `REDESIGN`.
