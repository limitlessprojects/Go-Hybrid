# Independent Second-Porter Replication — `03-sync-once-dialer` (Issue #4739 M2)

- **Target Program**: `examples/census/03-sync-once-dialer/original.go` (`71` lines)
- **Owned Replication Directory**: `spikes/w4739-expressiveness-census/replication-03/`
- **Protocol**: Independent port from `original.go`, `original_test.go`, and `expected.txt` alone prior to inspecting `examples/census/03-sync-once-dialer/{naive.hy,accepted.hy,REVERT_LOG.md}`.

---

## 1. Independent Replication Summary

- **Independent `naive.hy`**:
  - Lines: `67`
  - Frozen SHA-256: `267b1974935ede4376e1680540b757cfb9706480445df50d549bbe862ac3af74`
  - `hyb check --json --report-managed naive.hy` (`checker-naive.log` / `checker-naive.json`):
    - **Verdict**: `reject` (`2` errors, `0` warnings)
    - **Diagnostic 1**: `HYB-E3013` (`go-escape-captured-write`, Tier-0 rule `A5`) at `naive.hy:24:5` — closure in `d.once.do(fn() { ... })` writes captured binding `d` and is passed to a foreign Go call.
    - **Diagnostic 2**: `HYB-E3001` (`not-sendable-spawn`, Tier-0 rule `A1c`) at `naive.hy:51:9` — `&d` (`*dialer`) is not sendable across `task worker(w, reqs_per_worker, &d, results)`.
    - **Managed sites**: `0` block(s), `0 of 2` spawn/send sites resolved via `managed` (`0.0%`).

- **Independent `accepted.hy`**:
  - Lines: `74`
  - SHA-256: `af7fc199efcfefa18ff8f2ab12c6d097394983c199bae3a12cf8dd6ccb16c483`
  - `hyb check --json --report-managed accepted.hy` (`checker-accepted.log` / `checker-accepted.json`):
    - **Verdict**: `accept` (`0` errors, `0` warnings)
    - **Managed sites**: `0` block(s), `0 of 6` spawn/send sites resolved via `managed` (`0.0%`).
    - **Go-API escapes**: `0`
  - **Runtime verification**:
    - `$HYB build --race accepted.hy -o /tmp/census_rep03` built cleanly (`go1.26.9`, `--race`).
    - `/tmp/census_rep03` output: `dial_count=1 requests_served=32 endpoint=tcp://127.0.0.1:9000`
    - `diff -u .../expected.txt <(/tmp/census_rep03)` exited `0` (empty diff).

- **Independent Surgical Edits (`naive.hy` -> `accepted.hy`)**:
  1. **Actor ownership for lazy dial state** (answers `HYB-E3013` & `HYB-E3001`): Replaced `struct dialer` (`atomic.bool`, `sync.once`, `atomic.int64`, `target`, `endpoint`) and `fn (d *dialer) get_endpoint()` with `struct dial_req { reply chan<- string }`, `fn dialer_actor(target string, reqs <-chan dial_req, done chan<- int64)`, and `fn get_endpoint(reqs chan<- dial_req) string`. `dialer_actor` exclusively owns `endpoint` and `dials`, performing the 2ms dial once on the first request.
  2. **Worker channel parameter** (answers `HYB-E3001`): Changed `worker` parameter `d *dialer` to `dial_ch chan<- dial_req` and replaced `d.get_endpoint()` with `get_endpoint(dial_ch)`.
  3. **Actor lifecycle in `run_dialer`**: Spawned `task dialer_actor("127.0.0.1:9000", dial_ch, done)`, queried `ep := get_endpoint(dial_ch)`, closed `dial_ch`, and collected `dials := <-done`.
  4. **Unused imports removed**: Removed `import "sync"` and `import "sync/atomic"`.

- **Independent Rewrite Tax**:
  - `naive.hy`: `67` lines -> `accepted.hy`: `74` lines (`+7` net lines, `+10.45%`)
  - Line-level diff (`difflib` / `diff -u`): `43` unchanged lines, `24` deleted lines (`35.82%` of `naive.hy`), `31` added lines (`46.27%` of `naive.hy`), `max(del, add) / naive = 46.27%`, `(del + add) / (naive + accepted) = 39.01%`.

- **Independent Verdict**: **`REDESIGN`** (Tier-0 channel-mediated actor pattern; `0` `managed` blocks, `0` Go-API escapes).

---

## 2. Comparison Against `examples/census/03-sync-once-dialer`

| Metric | Primary Porter (`03-sync-once-dialer`) | Independent Replicator (`replication-03`) | Delta / Agreement |
| :--- | :--- | :--- | :--- |
| **Verdict** | `REDESIGN` | `REDESIGN` | **Exact match (0 spread)** |
| **`naive.hy` lines** | `65` | `67` | `+2` lines (`3.08%`) |
| **`naive.hy` rejects** | `2` (`HYB-E3013`, `HYB-E3001`) | `2` (`HYB-E3013`, `HYB-E3001`) | **Exact match** |
| **`accepted.hy` lines** | `81` | `74` | `-7` lines (**`8.64%` spread**, `<20%`) |
| **Rewrite tax (`max(del,add)/naive`)** | `44.62%` (`13` del, `29` add) | `46.27%` (`24` del, `31` add) | `+1.65 pp` |
| **Net line growth (`naive -> accepted`)** | `+24.62%` (`65 -> 81`) | `+10.45%` (`67 -> 74`) | `-14.17 pp` |
| **`managed` blocks** | `0` (`0 of 6` sites, `0.0%`) | `0` (`0 of 6` sites, `0.0%`) | **Exact match** |
| **Go-API escapes (`HYB-E3013`)** | `0` | `0` | **Exact match** |
| **`hyb build --race` vs `expected.txt`** | `diff` exit `0` | `diff` exit `0` | **Exact match** |

### Qualitative Comparison
- **Identical Diagnosis & Architectural Choice**: Both porters encountered the exact same two Tier-0 diagnostics (`HYB-E3013` on `d.once.do(...)` and `HYB-E3001` on `&d` in `task worker(...)`) and independently converged on the same Tier-0 redesign: a channel-mediated `dialer_actor` receiving `dial_req{reply: ...}` requests.
- **Minor Implementation Differences**:
  - The primary porter retained `struct dialer` (`atomic.bool`, `atomic.int64`) inside `dialer_actor` and returned `dials` via `*atomic.int64` while sending the final endpoint over `actor_done chan<- string`.
  - The independent replicator removed `struct dialer` and `sync/atomic` altogether, keeping `endpoint` and `dials` as actor-local variables and returning `dials` over `done chan<- int64` after querying `get_endpoint(dial_ch)` and closing `dial_ch`.
- **M2 Falsifier Check**:
  - Verdict spread: **0** (`REDESIGN` == `REDESIGN`).
  - Line-count spread between `accepted.hy` files: `|74 - 81| / 81 = 8.64%`, well below the **`<20%`** falsifier threshold in Issue #4739.
