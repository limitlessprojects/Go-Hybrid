// ============================================================================
// foreign-package-var-write-via-alias — Checker corpus (soundness issue
// #4930, alias follow-up on PR #4931: the falsifier measured that the
// direct-root fix still accepted every form below, with `go build -race`
// firing on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a LOCAL
// ALIAS. `xs := os.args` copies only the slice header — the backing array
// is still the package variable's, so a write through `xs` is a write to
// `os.Args`. The checker therefore tracks package-variable provenance on
// bindings: a binding whose current value resolves to a curated package
// variable (directly, through another provenance binding, or through a
// re-slice) carries the variable's write ban to every write site; a
// rebind to a clean value clears it. This mirrors how #123 followed the
// file-level `const` fix of #37 to copies of the const.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through a local alias of a curated
// package variable is rejected outside `managed(...)` (HYB-E3014).
//   [W1] `xs := os.args; xs[0] = "x"` — element store through the alias:
//        REJECT.
//   [W2] `ys := xs; ys[0] = "x"` — two-level alias: REJECT.
//   [W3] `set_first(xs, "x")` — alias passed to a helper whose parameter
//        is written through: REJECT.
//   [W4] closure capturing the alias writes `xs[0]`: REJECT.
//   [W5] `c := http.default_client; c.timeout = ...` — field store
//        through the alias: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   reads through aliases, an alias of a plain local, a rebind to a clean
//   value (provenance follows the latest value), writes inside
//   `managed(...)`, and [A1] `rest = append(rest, ...)` on a bare alias —
//   append only rebinds the alias's slice header, the falsifier's
//   race-clean form D.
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

fn main() {
    xs := os.args
    xs[0] = "x"                       // WRITE SITE [W1] — VIOLATION: element store through the alias
    ys := xs
    ys[0] = "x"                       // WRITE SITE [W2] — VIOLATION: two-level alias
    set_first(xs, "x")                // WRITE SITE [W3] — VIOLATION: alias to a writing parameter
    f := fn() { xs[0] = "x" }         // WRITE SITE [W4] — VIOLATION: alias captured by a closure
    f()
    c := http.default_client
    c.timeout = time.second           // WRITE SITE [W5] — VIOLATION: field store through the alias
    rest := os.args
    rest = append(rest, "x")          // [A1] ACCEPT: append on a bare alias rebinds its header only
    _ = rest
}
