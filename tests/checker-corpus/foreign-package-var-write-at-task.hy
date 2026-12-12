// ============================================================================
// foreign-package-var-write-at-task — Checker corpus (soundness issue #4930,
// reported against main 762d806; the write rejection lands with this fix).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots. A curated package
// variable (`os.args`, `io.eof`, `http.default_client`, ...) lowers to Go
// package-level state that every task body reaches ambiently: nothing
// crosses the spawn site (`worker` receives only an id and a channel), so
// the O4 spawn/send check-sites never see the state, and before this fix
// every write below was accepted — the emitter produced `os.Args[0] = id`,
// the two tasks raced, and `hyb check` said `OK (0 diagnostics)` while
// `go run -race` reported WARNING: DATA RACE 10/10 runs (issue #4930).
// This is the issue #37 class with a foreign root: #37/#123 froze writes
// through a file-level `const`; the same ambient reach exists through the
// curated packages the checker itself resolves.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write rooted at a curated package variable
// is rejected outside `managed(...)` (HYB-E3014) — element store, field
// store, rebind, or passing the variable to a parameter / foreign call
// that writes through it. Reads stay legal.
//   [W1] `os.args[0] = id` — element store in a task body: REJECT.
//   [W2] `io.eof = errors.new(...)` — whole-variable rebind: REJECT.
//   [W3] `http.default_client.timeout = ...` — field store through the
//        variable: REJECT.
//   [W4] `set_first(os.args, "x")` — passed to a helper whose parameter
//        is written through (`xs[0] = v`): REJECT.
//   [W5] `sort.strings(os.args)` — passed to a foreign in-place mutator:
//        REJECT.
//   The accept side (reads of the same variables, writes inside
//   `managed(...)`, writes to plain locals) is pinned in
//   hy-check/tests/package_var_write.rs.
//
// ---- Expected verdict (registered 2026-11-29 with the fix) ----
// EXPECTED-VERDICT: REJECT PKGVAR
//   REJECT — the FIRST error carries tier0_rule PKGVAR (HYB-E3014).
//   Legal routes: copy the value into a local and write to the copy,
//   pass state explicitly (parameter / channel), or take the explicit
//   auditable hatch `managed("why", "mutex"|"interop")`.
//
// ---- Annotations / managed ----
//   lifetime annotations: 0. `managed` blocks: 0 — as written the program
//   NEEDS one of the legal routes. No expected runtime output is pinned:
//   this is a checker-verdict test, not an execution test.
// ============================================================================

fn set_first(xs []string, v string) {
    xs[0] = v
}

fn worker(id string, done chan<- bool) {
    os.args[0] = id   // WRITE SITE [W1] — VIOLATION: element store through os.args
    done <- true
}

fn main() {
    done := make(chan bool, 2)
    task worker("a", done)
    task worker("b", done)
    <-done
    <-done
    io.eof = errors.new("boom")                 // WRITE SITE [W2] — VIOLATION: rebind of io.eof
    http.default_client.timeout = time.second   // WRITE SITE [W3] — VIOLATION: field store through http.default_client
    set_first(os.args, "x")                     // WRITE SITE [W4] — VIOLATION: os.args to a writing parameter
    sort.strings(os.args)                       // WRITE SITE [W5] — VIOLATION: os.args to a foreign mutator
}
