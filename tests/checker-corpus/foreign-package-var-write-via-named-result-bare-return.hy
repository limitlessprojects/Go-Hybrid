// ===========================================================================
// foreign-package-var-write-via-named-result-bare-return — Checker corpus
// (soundness issue #4930, seventh alias follow-up on PR #4931: a
// falsifier re-measured head 7a85c6ab (PR #5149, the summaries
// change) and found the form below still accepted, with
// `go build -race` firing 10/10 on the emitted Go).
//
// PURPOSE: pin the O4 perimeter on FOREIGN roots reached through a
// NAMED RESULT that is assigned and then BARE-RETURNED. The
// summaries walk populated each return position only from the
// `return` statement's value list; a bare `return` supplies no
// values, so `fn get() (ys strs) { ys = os.args; return }` handed
// the variable back invisibly — while its one-token-away twin
// `return ys` was rejected. The named result's binding was seeded
// in the walk and restamped by the assignment; it just was never
// consulted at the return.
//
// The summary walk's `Return` arm now seeds every position the
// value list does not cover — all of them for a bare `return` —
// from the named result's CURRENT binding provenance at the return
// point, so the bare spelling is judged exactly like the explicit
// one. A named result rebound to a clean value before the return
// stays clean (the seed reads the restamped binding), and the
// parameter-passthrough and method-route spellings flow through
// the same seed; those sides are pinned in
// hy-check/tests/package_var_write.rs.
//
// ---- Tier-0 rule set applied ----
// O4 (check-sites) + PKGVAR: a write through the result of a callee
// whose named result carries a curated package variable at the
// bare `return` is rejected outside `managed(...)` (HYB-E3014).
//   [W1] `ys := get(); ys[0] = "x"` where `get` assigns `os.args`
//        to its named result and bare-returns — REJECT.
//   [W2] `ys, ok := get2(); ys[0] = "x"` where `get2` assigns
//        `os.args` to its named FIRST result (with a named second
//        result also assigned) and bare-returns — REJECT.
//   [W3] `ws := cfg{}.get(); ws[0] = "x"` where the METHOD `get`
//        assigns `os.args` to its named result and bare-returns —
//        the method-route spelling: REJECT.
//   The accept side is pinned in hy-check/tests/package_var_write.rs:
//   a named result assigned only a clean value and bare-returned,
//   and a named result rebound to a clean value before the bare
//   return, both stay legal.
//
// ---- Expected verdict (registered 2026-12-09 with the fix) ----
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
// ===========================================================================

type strs = []string

fn get() (ys strs) {
    ys = os.args
    return
}

fn get2() (ys strs, ok bool) {
    ys = os.args
    ok = true
    return
}

struct cfg {
    xs []string
}

fn (c cfg) get() (ys strs) {
    ys = os.args
    return
}

fn main() {
    ys := get()
    ys[0] = "x"                        // WRITE SITE [W1] — VIOLATION: variable bare-returned through the callee's named result

    zs, ok := get2()
    if ok {
        zs[0] = "x"                    // WRITE SITE [W2] — VIOLATION: named first result bare-returned, second result named too
    }

    ws := cfg{}.get()
    ws[0] = "x"                        // WRITE SITE [W3] — VIOLATION: method bare-returning the variable through its named result
}
