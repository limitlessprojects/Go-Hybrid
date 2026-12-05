// ============================================================================
// foreign-package-var-write-via-call-result — Checker corpus (soundness
// issue #4930, second alias follow-up on PR #4931: a falsifier measured
// the binding-level alias fix still accepting every form below, with
// `go build -race` firing 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a CALL
// RESULT. `ys := identity(xs)` where `xs := os.args`: the callee hands
// its argument's storage straight back, so `ys[0] = "x"` writes
// `os.Args`. The alias link cannot carry this — `record_alias` needs
// the root binding's shape, and a binding initialised from a curated
// package variable has shape Unknown (the curated surface carries no
// type info for package-level variables). The provenance map needs no
// shape: a call result inherits the provenance of its receiver or of
// any argument, the same conservative no-summary stance `record_alias`
// takes for the #38 alias link. The one exception is a call that
// provably returns a fresh copy (#194: every return builds
// `append([]T{}, ...)` of pure-value elements) — its result is new
// storage by construction and inherits nothing.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through a call result that handed
// back a curated package variable's storage is rejected outside
// `managed(...)` (HYB-E3014).
//   [W1] `ys := identity(xs); ys[0] = "x"` — identity call on the
//        alias: REJECT.
//   [W2] `zs := ys; zs[0] = "x"` — a plain copy of the call result
//        keeps the ban: REJECT.
//   [W3] `ys := idp(c); ys.timeout = ...` where
//        `c := http.default_client` — the pointer form through a call
//        result, field store at the far end: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   call results of clean arguments, and results of provably-fresh
//   copy callees (`append([]T{}, ...)` builders) even when the
//   argument is a package variable alias.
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

fn identity(xs []string) []string {
    return xs
}

fn idp(c *http.client) *http.client {
    return c
}

fn main() {
    xs := os.args
    ys := identity(xs)
    ys[0] = "x"                         // WRITE SITE [W1] — VIOLATION: write through the call result
    zs := ys
    zs[0] = "x"                         // WRITE SITE [W2] — VIOLATION: copy of the call result
    c := http.default_client
    pc := idp(c)
    pc.timeout = time.second            // WRITE SITE [W3] — VIOLATION: pointer through a call result
    _ = zs
}
